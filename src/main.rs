mod backend;
mod decorations;
mod grabs;
mod handlers;
mod input;
mod ipc;
mod region;
mod render;
mod signals;
mod state;
mod surface_tree;
#[cfg(test)]
mod tests;
mod xwayland;

use clap::Parser;
use state::{ClientState, Syndr};
use std::sync::Arc;

/// A trackpad-first infinite canvas Wayland compositor.
///
/// With no subcommand, starts the compositor, auto-detecting the backend (udev
/// on a TTY, winit when nested). The `msg` subcommand instead talks to an
/// already-running instance over its IPC socket.
#[derive(Parser)]
#[command(
    name = "syndr",
    version,
    after_help = concat!("Documentation & source: ", env!("CARGO_PKG_REPOSITORY"))
)]
struct Cli {
    /// Backend to use (default: udev on a TTY, winit if nested)
    #[arg(long, value_name = "udev|winit")]
    backend: Option<String>,
    /// Use an alternate config file
    #[arg(long, value_name = "PATH")]
    config: Option<std::path::PathBuf>,
    /// Validate the config and exit
    #[arg(long)]
    check_config: bool,
    /// Durable session file path. Overrides the default; lets a nested winit
    /// dev session opt into session restore (it skips it otherwise).
    #[arg(long, value_name = "PATH")]
    session_file: Option<std::path::PathBuf>,
    #[command(subcommand)]
    command: Option<Sub>,
}

#[derive(clap::Subcommand)]
enum Sub {
    /// Send a command to the running compositor over its IPC socket.
    ///
    /// Auto-targets the instance named by `WAYLAND_DISPLAY` (override with
    /// `SYNDR_SOCKET`).
    ///
    /// A window command selects its target by `app_id` substring
    /// (case-insensitive) or by `--id <n>`, the stable id `state` prints.
    /// Widgets match no `app_id` search — reach one by `--id`.
    ///
    /// Add `--json` for the raw JSON reply. A command that fails (bad value, no
    /// match, no focused window) prints an error to stderr and exits non-zero,
    /// so scripts can branch on it.
    Msg {
        /// Print the raw JSON reply
        #[arg(long, global = true)]
        json: bool,
        #[command(subcommand)]
        msg: ipc::client::Msg,
    },
}

/// Wrap the system allocator with Tracy's profiled allocator when the
/// allocations feature is on. Tracks every allocation on the timeline; only
/// useful when chasing allocation hotspots.
#[cfg(feature = "profile-with-tracy-allocations")]
#[global_allocator]
static GLOBAL: tracy_client::ProfiledAllocator<std::alloc::System> =
    tracy_client::ProfiledAllocator::new(std::alloc::System, 100);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    // `syndr msg ...` runs as a client and exits — before any backend, event
    // loop, or signal blocking.
    if let Some(Sub::Msg { json, msg }) = &cli.command {
        if let Err(e) = ipc::client::run(msg, *json) {
            eprintln!("syndr msg: {e}");
            std::process::exit(1);
        }
        return Ok(());
    }

    // Block SIGINT/SIGTERM/SIGHUP before any threads spawn so they're
    // delivered via signalfd (see signals::listen) instead of killing the
    // process. Child threads inherit the mask; spawn_command clears it for
    // exec'd children.
    signals::block_early()?;

    // Start Tracy server connection BEFORE other threads spawn so they're
    // captured. No-op without the profile-with-tracy feature.
    #[cfg(feature = "profile-with-tracy")]
    tracy_client::Client::start();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::builder()
                .with_default_directive(tracing_subscriber::filter::LevelFilter::INFO.into())
                .from_env_lossy(),
        )
        .init();

    state::raise_nofile_limit();

    for (old, new) in syndr::legacy_names::migrate_dirs(&syndr::legacy_names::user_bases()) {
        tracing::info!(
            "moved {} to {} (syndr was renamed)",
            old.display(),
            new.display()
        );
    }

    // --config <path>: override config file (useful for nested/test sessions).
    // Set before --check-config so validation targets the requested file.
    if let Some(path) = &cli.config {
        syndr::config::set_config_path(path);
        let resolved = syndr::config::config_path();
        // Only directories are rejected outright — `--config <(gen-config)` is
        // a pipe, and read_to_string is happy with it.
        let problem = match std::fs::metadata(&resolved) {
            Ok(m) if m.is_dir() => Some("is a directory".to_string()),
            Ok(_) => None,
            Err(e) => Some(e.to_string()),
        };
        // A file the user named explicitly has to be there. Falling back to
        // built-in defaults would look like the config was silently ignored.
        if let Some(problem) = problem {
            eprintln!("syndr: --config {}: {problem}", resolved.display());
            std::process::exit(1);
        }
    }

    if cli.check_config {
        // Printed rather than returned so the TOML parse error keeps its
        // multi-line caret diagram: main's Box<dyn Error> is Debug-formatted.
        let warnings =
            match syndr::config::Config::check_from(&syndr::config::effective_config_path()) {
                Ok(warnings) => warnings,
                Err(e) => {
                    eprintln!("syndr: {e}");
                    std::process::exit(1);
                }
            };
        // stdout so the summary survives RUST_LOG=error, which also swallows
        // push_warn's own logging — hence a count instead of a bare "OK".
        match warnings.len() {
            0 => println!("Config OK"),
            n => println!("Config OK, {n} warning(s)"),
        }
        return Ok(());
    }

    // --backend: default udev on bare metal, winit if nested.
    let backend_name = cli.backend.clone().unwrap_or_else(|| {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some() {
            "winit".to_string()
        } else {
            "udev".to_string()
        }
    });

    let mut event_loop: smithay::reexports::calloop::EventLoop<Syndr> =
        smithay::reexports::calloop::EventLoop::try_new()?;

    // signalfd path so SIGTERM from systemd / `pkill syndr` goes through
    // the same clean exit as the Quit keybind.
    signals::listen(&event_loop.handle());

    let display = smithay::reexports::wayland_server::Display::<Syndr>::new()?;

    let mut data = Syndr::new(
        display.handle(),
        event_loop.handle(),
        event_loop.get_signal(),
    );

    // Scan the desktop-entry database off-thread so the first `suspend-window`
    // (or `suspend_on_close`) never parses hundreds of files on the input path.
    data.warm_desktop_entry_cache();

    // A nested winit dev session skips persistence unless --session-file
    // overrides (so it can't clobber the real udev session). Must happen
    // before backend init so udev's connector scan can seed fresh-boot cameras.
    data.session_store.path = match &cli.session_file {
        Some(path) => Some(path.clone()),
        None if backend_name == "udev" => syndr::session::default_session_path(),
        None => None,
    };
    data.state_file.dir = state::state_file_dir_for(
        &backend_name,
        std::env::var("XDG_RUNTIME_DIR")
            .ok()
            .map(std::path::PathBuf::from),
    );
    data.load_session();

    // Initialize backend BEFORE setting WAYLAND_DISPLAY.
    match backend_name.as_str() {
        "udev" => {
            let dev = backend::udev::init_udev(&mut event_loop, &mut data)?;
            data.udev_device = Some(dev);
        }
        _ => backend::winit::init_winit(&mut event_loop, &mut data)?,
    }

    // Deferred until here: the restored focus is only handed over when its
    // stand-in is on screen, which needs the boot outputs and their seeded
    // cameras to exist.
    data.apply_restored_focus();

    // Register Wayland Display as a calloop source for auto client dispatch.
    let display_source = smithay::reexports::calloop::generic::Generic::new(
        display,
        smithay::reexports::calloop::Interest::READ,
        smithay::reexports::calloop::Mode::Level,
    );
    event_loop
        .handle()
        .insert_source(display_source, |_, display, data: &mut Syndr| {
            // SAFETY: Display is never dropped while the Generic source is alive.
            unsafe { display.get_mut() }.dispatch_clients(data).ok();
            Ok(smithay::reexports::calloop::PostAction::Continue)
        })?;

    let listening_socket = smithay::wayland::socket::ListeningSocketSource::new_auto()?;
    let socket_name = listening_socket
        .socket_name()
        .to_string_lossy()
        .into_owned();
    tracing::info!("Listening on WAYLAND_DISPLAY={socket_name}");
    unsafe { std::env::set_var("WAYLAND_DISPLAY", &socket_name) };
    unsafe { std::env::set_var("XDG_SESSION_TYPE", "wayland") };
    unsafe { std::env::set_var("XDG_CURRENT_DESKTOP", "syndr") };
    // Toolkit env vars (MOZ_ENABLE_WAYLAND, QT_QPA_PLATFORM, ...) live in
    // Config::load() with user [env] overrides taking precedence.
    unsafe { std::env::set_var("XDG_SESSION_CLASS", "user") };
    unsafe { std::env::set_var("XDG_SESSION_DESKTOP", "syndr") };

    // Add WAYLAND_DISPLAY to child_env for autostart commands
    data.config
        .child_env
        .insert("WAYLAND_DISPLAY".to_string(), socket_name.clone());

    // The IPC socket name derives from WAYLAND_DISPLAY, so start it now that the
    // wayland display is known — this lets `syndr msg` auto-target this instance.
    match crate::ipc::IpcServer::new(&event_loop.handle(), &socket_name) {
        Ok(server) => data.ipc_server = Some(server),
        Err(e) => tracing::warn!("IPC server failed to start: {e}"),
    }

    // A nested instance is a window inside another session: exporting its
    // displays would point that session's services and D-Bus activations at
    // sockets that go away with the window.
    let export_to_session = backend_name == "udev";

    // Export only session-level vars to the service manager and D-Bus. Pass them through
    // Command::env() rather than relying on process env — the policy is "don't
    // touch process env at runtime", so the shell-out gets only what we hand it.
    if export_to_session {
        let session_vars = [
            ("WAYLAND_DISPLAY", socket_name.as_str()),
            ("XDG_CURRENT_DESKTOP", "syndr"),
            ("XDG_SESSION_TYPE", "wayland"),
            ("XDG_SESSION_DESKTOP", "syndr"),
        ];
        let names = session_vars
            .iter()
            .map(|(k, _)| *k)
            .collect::<Vec<_>>()
            .join(" ");
        let cmd = session_import_command(&names);
        match std::process::Command::new("/bin/sh")
            .args(["-c", &cmd])
            .envs(session_vars.iter().copied())
            .spawn()
        {
            Ok(mut child) => {
                // JUSTIFICATION: only a warning, like the spawn failure below: the session works without the import; only user services started later miss the variables
                if let Err(e) = child.wait() {
                    tracing::warn!("Error waiting for environment import: {e}");
                }
            }
            Err(e) => tracing::warn!("Failed to import environment: {e}"),
        }
    }

    // READY=1 lets graphical-session.target units (e.g. foot-server.socket
    // gated on ConditionEnvironment=WAYLAND_DISPLAY) evaluate post-export.
    // unset_env=true so children don't inherit NOTIFY_SOCKET.
    if let Err(e) = sd_notify::notify(true, &[sd_notify::NotifyState::Ready]) {
        tracing::warn!("Failed to send READY=1 to systemd: {e}");
    }

    event_loop
        .handle()
        .insert_source(listening_socket, |stream, _, data: &mut Syndr| {
            tracing::info!("New client connected");
            if let Err(e) = data
                .display_handle
                .insert_client(stream, Arc::new(ClientState::default()))
            {
                tracing::warn!("Failed to insert client: {e}");
            }
        })?;

    // inotify watch instead of an mtime poll, so an idle session never wakes
    // the CPU. Watch the directory, not the file: editor atomic-saves replace
    // the file's inode, which would silently kill a file-level watch.
    {
        use inotify::{Inotify, WatchMask};
        use smithay::reexports::calloop::{Interest, Mode, PostAction, generic::Generic};
        use std::os::fd::AsFd;

        let config_path = syndr::config::config_path();
        let settings_path = syndr::config::layers::settings_path();
        let layered_mtime = move || syndr::config::layers::stamp(&config_path, &settings_path);
        data.config_file_mtime = layered_mtime();
        let config_path = syndr::config::config_path();
        // Resolve symlinks so a config linked from a dotfiles repo is watched at
        // its real location; fall back to the literal path when it doesn't exist
        // yet, so a later CREATE still fires.
        let watch_path =
            std::fs::canonicalize(&config_path).unwrap_or_else(|_| config_path.clone());
        let config_dir = watch_path.parent().map(|p| p.to_owned());
        // A missing directory would disable the watch for the whole session,
        // so a config written later (or the first settings write) never
        // reloaded.
        if let Some(dir) = &config_dir
            && let Err(e) = std::fs::create_dir_all(dir)
        {
            tracing::warn!("cannot create {dir:?}: {e}");
        }
        let config_name = watch_path.file_name().map(|n| n.to_owned());

        match (config_dir, Inotify::init()) {
            (Some(config_dir), Ok(mut inotify)) => {
                if let Err(e) = inotify.watches().add(
                    &config_dir,
                    WatchMask::CLOSE_WRITE
                        | WatchMask::MOVED_TO
                        | WatchMask::CREATE
                        | WatchMask::DELETE
                        | WatchMask::MOVED_FROM,
                ) {
                    tracing::warn!("Config hot-reload disabled: cannot watch {config_dir:?}: {e}");
                } else {
                    // calloop only hands the callback a shared ref to the Generic's
                    // payload, but read_events needs &mut. Poll a dup'd fd (same
                    // inotify description) and keep the instance in the closure,
                    // where it can be read mutably.
                    match inotify.as_fd().try_clone_to_owned() {
                        Ok(watch_fd) => {
                            let source = Generic::new(watch_fd, Interest::READ, Mode::Level);
                            let registered = event_loop.handle().insert_source(
                                source,
                                move |_, _, data: &mut Syndr| {
                                    let mut buffer = [0u8; 1024];
                                    let touched = match inotify.read_events(&mut buffer) {
                                        Ok(events) => events.filter_map(|e| e.name).any(|n| {
                                            Some(n) == config_name.as_deref()
                                                || n == syndr::config::layers::SETTINGS_FILE
                                        }),
                                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                                            false
                                        }
                                        Err(e) => {
                                            tracing::warn!("inotify read error: {e}");
                                            false
                                        }
                                    };
                                    // One save can emit several events (e.g. CREATE +
                                    // MOVED_TO on an atomic rename); reload only when
                                    // either file's stamp changes.
                                    if touched {
                                        let mtime = layered_mtime();
                                        if mtime != data.config_file_mtime {
                                            data.config_file_mtime = mtime;
                                            data.reload_config();
                                        }
                                    }
                                    Ok(PostAction::Continue)
                                },
                            );
                            if let Err(e) = registered {
                                tracing::warn!("Config hot-reload disabled: {e}");
                            }
                        }
                        Err(e) => {
                            tracing::warn!("Config hot-reload disabled: fd clone failed: {e}");
                        }
                    }
                }
            }
            (None, _) => {
                tracing::warn!("Config hot-reload disabled: config path has no parent directory");
            }
            (_, Err(e)) => {
                tracing::warn!("Config hot-reload disabled: inotify init failed: {e}");
            }
        }
    }

    // Drives the off-screen frame-callback heartbeat when no rendering is
    // happening (#141); see send_frame_callbacks_fallback. Must stay strictly
    // longer than FRAME_CALLBACK_THROTTLE (995ms), or smithay's `elapsed >
    // throttle` gate never fires.
    event_loop.handle().insert_source(
        smithay::reexports::calloop::timer::Timer::from_duration(std::time::Duration::from_secs(1)),
        |_, _, data: &mut Syndr| {
            crate::render::send_frame_callbacks_fallback(data);
            smithay::reexports::calloop::timer::TimeoutAction::ToDuration(
                std::time::Duration::from_secs(1),
            )
        },
    )?;

    // Built-in night light: one look a minute (a few µs), only while enabled
    // or while a correction is still shown.
    event_loop.handle().insert_source(
        smithay::reexports::calloop::timer::Timer::from_duration(std::time::Duration::from_secs(2)),
        |_, _, data: &mut Syndr| {
            data.apply_night_light();
            smithay::reexports::calloop::timer::TimeoutAction::ToDuration(
                std::time::Duration::from_secs(60),
            )
        },
    )?;

    // After WAYLAND_DISPLAY is set so satellite can connect as a Wayland client.
    xwayland::setup(&mut data, export_to_session);

    // Auto-reap children. Must run after backend init — libseat uses
    // waitpid() during session setup.
    unsafe { libc::signal(libc::SIGCHLD, libc::SIG_IGN) };

    // Defer startup launches so the event loop is running first — GTK apps
    // (swaync) need Wayland event processing before they connect. Restored
    // relaunches also need `DISPLAY` in `child_env`, which is set by now.
    let autostart = data.autostart.clone();
    event_loop.handle().insert_source(
        smithay::reexports::calloop::timer::Timer::from_duration(std::time::Duration::from_millis(
            100,
        )),
        move |_, _, data: &mut Syndr| {
            data.start_restored_relaunches();
            for cmd in &autostart {
                tracing::info!("Autostart: {cmd}");
                state::spawn_command(cmd, &data.config.child_env);
            }
            // No systemd user manager starts XDG autostart entries under runit
            // (Void, xcyOS) or OpenRC: syndr does. Nested, the outer session has.
            let systemd = std::path::Path::new("/run/systemd/system").is_dir();
            if export_to_session && data.config.xdg_autostart.wanted(systemd) {
                let env = |k: &str| std::env::var(k).ok();
                let dirs = syndr::xdg_autostart::dirs(
                    env("XDG_CONFIG_HOME").as_deref(),
                    env("HOME").as_deref(),
                    env("XDG_CONFIG_DIRS").as_deref(),
                );
                let in_path = |p: &str| {
                    std::env::var_os("PATH").is_some_and(|path| {
                        std::env::split_paths(&path).any(|d| d.join(p).is_file())
                    })
                };
                for e in syndr::xdg_autostart::entries(&dirs, &["syndr"], &in_path) {
                    let cmd = syndr::xdg_autostart::shell_line(&e.argv);
                    tracing::info!("XDG autostart {}: {cmd}", e.file);
                    state::spawn_command(&cmd, &data.config.child_env);
                }
            }
            smithay::reexports::calloop::timer::TimeoutAction::Drop
        },
    )?;

    tracing::info!("Starting event loop — launch apps with: WAYLAND_DISPLAY={socket_name} <app>");
    let run_result = event_loop.run(None, &mut data, |data| {
        backend::udev::render_if_needed(data);
        // Expire suspend / real-close marks a refused close left behind, and
        // garbage-collect pending relaunches past their deadline. The fixture
        // drives these with an injected `now`; production uses the wall clock
        // here (the only wall-clock read for these deadlines). Ahead of the
        // shared refresh, so its adoption sweep reveals a deferral whose
        // deadline just passed on this tick rather than the next.
        let now = std::time::Instant::now();
        data.sweep_marks(now);
        data.sweep_pending_relaunches(now);
        data.refresh_and_flush_clients();
        // Last, so a camera animation that ticked during this iteration's
        // render is diffed at the position it actually reached.
        data.session_store_watch_cameras();
    });

    // Deliberately no durable session write here: by this point the batch that
    // stopped the loop has already dispatched whatever client disconnects came
    // with it, so a rebuild would serialize a drained stage over a good file
    // (see `Syndr::session_store_mark_dirty`).
    data.remove_state_file();

    run_result?;
    Ok(())
}

/// The shell line that hands session variables to whatever starts the user's
/// services: runit user services through Turnstile on xcyOS and Void
/// (`turnstile-update-runit-env`), the systemd user manager elsewhere, and
/// D-Bus activation everywhere. Each tool runs only when it is installed, so
/// a runit system logs no "systemctl: not found".
pub(crate) fn session_import_command(names: &str) -> String {
    format!(
        "hash turnstile-update-runit-env 2>/dev/null && turnstile-update-runit-env {names}; \
         hash systemctl 2>/dev/null && systemctl --user import-environment {names}; \
         hash dbus-update-activation-environment 2>/dev/null && \
         dbus-update-activation-environment {names}; true"
    )
}

#[cfg(test)]
mod session_import_tests {
    use super::session_import_command;

    // xcyOS/Void: no systemctl, so every exporter must be guarded by `hash`
    // and Turnstile's runit exporter must be among them.
    #[test]
    fn every_exporter_is_guarded_and_runit_comes_first() {
        let cmd = session_import_command("WAYLAND_DISPLAY");
        for tool in [
            "turnstile-update-runit-env",
            "systemctl",
            "dbus-update-activation-environment",
        ] {
            assert!(
                cmd.contains(&format!("hash {tool} 2>/dev/null && {tool}")),
                "{tool} unguarded in {cmd}"
            );
        }
        assert!(cmd.find("turnstile").unwrap() < cmd.find("systemctl").unwrap());
    }
}
