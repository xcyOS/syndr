//! `resources/syndr-session` and the shipped extras on a runit system (xcyOS,
//! Void): no systemd user manager, elogind for power, maybe Turnstile's bus.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::Command;

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/resources/syndr-session");

struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    fn new(name: &str) -> Sandbox {
        let root =
            std::env::temp_dir().join(format!("syndr-session-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for d in ["home", "bin", "run"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        let sb = Sandbox { root };
        // what syndr-session ran, one line of arguments per call
        sb.stub(
            "syndr",
            "echo \"syndr $*\" >>\"$LOG\"; echo \"bus=${DBUS_SESSION_BUS_ADDRESS:-}\" >>\"$LOG\"",
        );
        sb.stub(
            "dbus-run-session",
            "echo \"dbus-run-session $*\" >>\"$LOG\"; exec \"$@\"",
        );
        // a stray systemctl (or a real one on the test machine) must not divert the script
        sb.stub("systemctl", "exit 1");
        // a login shell's /etc/profile may reset PATH: the user's ~/.profile puts the stubs first again
        fs::write(
            sb.root.join("home/.profile"),
            format!("PATH={}:$PATH\nexport PATH\n", sb.bin().display()),
        )
        .unwrap();
        sb
    }

    fn bin(&self) -> PathBuf {
        self.root.join("bin")
    }

    fn stub(&self, name: &str, body: &str) {
        let p = self.bin().join(name);
        fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Run the script the way a greeter does: a minimal environment, SHELL unset.
    fn run(&self) -> String {
        let log = self.root.join("log");
        let out = Command::new("/bin/sh")
            .arg(SCRIPT)
            .env_clear()
            .env("PATH", format!("{}:/usr/bin:/bin", self.bin().display()))
            .env("HOME", self.root.join("home"))
            .env("XDG_RUNTIME_DIR", self.root.join("run"))
            .env("LOG", &log)
            .output()
            .unwrap();
        let ran = fs::read_to_string(&log).unwrap_or_default();
        assert!(
            out.status.success(),
            "syndr-session failed: {}\nran:\n{ran}",
            String::from_utf8_lossy(&out.stderr)
        );
        ran
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn starts_without_shell_and_brings_its_own_bus() {
    let sb = Sandbox::new("nobus");
    let ran = sb.run();
    assert_eq!(
        ran.lines().collect::<Vec<_>>(),
        [
            "dbus-run-session syndr --backend udev",
            "syndr --backend udev",
            "bus="
        ],
    );
}

#[test]
fn joins_the_bus_the_user_already_runs() {
    let sb = Sandbox::new("bus");
    let bus = sb.root.join("run/bus");
    let _listener = UnixListener::bind(&bus).unwrap();
    sb.stub("dbus-send", "exit 0");
    let ran = sb.run();
    assert_eq!(
        ran.lines().collect::<Vec<_>>(),
        [
            "syndr --backend udev".to_string(),
            format!("bus=unix:path={}", bus.display())
        ],
    );
}

#[test]
fn a_dead_bus_socket_is_not_joined() {
    let sb = Sandbox::new("deadbus");
    let _listener = UnixListener::bind(sb.root.join("run/bus")).unwrap();
    sb.stub("dbus-send", "exit 1");
    let ran = sb.run();
    assert!(
        ran.starts_with("dbus-run-session syndr --backend udev\n"),
        "{ran}"
    );
}

/// Power actions go through logind's own client: elogind's loginctl on Void,
/// systemd-logind's on systemd distributions; systemctl exists only on the
/// latter. Nothing shipped outside the session script's systemd branch and
/// the opt-in units calls it.
#[test]
fn shipped_files_never_call_systemctl() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = vec![root.join("config.reference.toml")];
    for d in ["extras/scripts", "resources"] {
        for e in fs::read_dir(root.join(d)).unwrap().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".service") && !name.ends_with(".target") && name != "syndr-session"
            {
                files.push(e.path());
            }
        }
    }
    for f in files {
        let Ok(text) = fs::read_to_string(&f) else {
            continue;
        };
        assert!(
            !text.contains("systemctl"),
            "{} calls systemctl",
            f.display()
        );
    }
}
