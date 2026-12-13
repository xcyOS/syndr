<h1 align="center">syndr</h1>
<p align="center">The infinite-canvas Wayland compositor of <a href="https://github.com/xcyOS">xcyOS</a>.</p>
<p align="center"><a href="LICENSE"><img alt="License: GPL-3.0-or-later" src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue"></a></p>

> [!NOTE]
> syndr is a fork of [driftwm](https://github.com/malbiruk/driftwm) by Klim Kostiuk, renamed and reworked as
> the default compositor of xcyOS, paired with [yarro](https://github.com/xcyOS/yarro). All credit for the
> compositor it grew from goes to driftwm and its contributors; see [NOTICE](NOTICE). Please report syndr bugs
> here, not upstream.

Traditional window managers arrange windows to fit your screen. Stacking compositors do so by piling windows on top of each other; tiling compositors do so by squeezing them to fit and utilizing workspaces.

`syndr` is an infinite-canvas compositor: windows live at their native size on an infinite 2D canvas, and your display is a camera viewing it. When two windows come close, they snap together, forming implicit groups that can be moved, resized, and viewed together. No tiling, no workspaces, window overlaps happen only on purpose.

Navigation is built around trackpad gestures, but every gesture has a mouse or keyboard equivalent and touchscreens have their own bindings, so it works the same on a laptop and at a desk.

Built on [smithay](https://github.com/Smithay/smithay). Inspired by [vxwm](https://codeberg.org/wh1tepearl/vxwm); borrows implementation details from [niri](https://github.com/YaLTeR/niri).

> [!WARNING]
> syndr is young and moves fast. Report problems at [xcyOS/syndr issues](https://github.com/xcyOS/syndr/issues).

## The xcyOS desktop

syndr is one half of the default xcyOS desktop:

| piece | what it does |
| --- | --- |
| **syndr** | the compositor: the canvas, windows, input, outputs |
| [yarro](https://github.com/xcyOS/yarro) | the shell: bar, launcher, dock, notifications, lock screen, settings |
| [apps](https://github.com/xcyOS/apps) | xcy-files, xcy-view, xcy-play, xcy-shot |
| [login](https://github.com/xcyOS/login) | xcy-login, the greetd login screen |
| [pkgs](https://github.com/xcyOS/pkgs) | the xbps templates that build all of them for Void |

On xcyOS they come together as the `xcyos-syndr` package, which is what the premier ISO edition
installs (syndr, yarro, xcy-login, with labwc as the fallback session for virtual machines); the
mainstream edition carries niri, Hyprland and mango instead. xcy-login itself runs inside syndr, with a
config that turns XDG autostart off at the login screen. syndr still works on its own with any
`wlr-layer-shell` shell or bar.

## Features

### Pan & zoom

Infinite 2D canvas with viewport panning, zoom, and scroll momentum. A quick
flick carries the viewport smoothly until friction stops it.

<details><summary><b>Pan &amp; zoom bindings</b></summary>

| Input              | Action            | Context   |
| ------------------ | ----------------- | --------- |
| 3-finger swipe     | Pan viewport      | anywhere  |
| Trackpad scroll    | Pan viewport      | on-canvas |
| `Mod` + LMB drag   | Pan viewport      | anywhere  |
| `Mod+Ctrl` + arrow | Pan viewport      | —         |
| 2-finger pinch     | Zoom              | on-canvas |
| 3-finger pinch     | Zoom              | anywhere  |
| Mouse wheel        | Zoom              | on-canvas |
| `Mod` + scroll     | Zoom at cursor    | anywhere  |
| `Mod+=` / `Mod+-`  | Zoom in / out     | —         |
| `Mod+0`            | Reset zoom to 1.0 | —         |

</details>

### Window navigation

Jump to the nearest window in any direction. MRU cycling (`Alt-Tab`) with
hold-to-commit. Zoom-to-fit shows all windows at once. Configurable _anchors_
act as navigation targets for directional jumps even with no window there —
useful for areas with pinned widgets. _Bookmarks_: named canvas
spots the camera jumps straight to.

<details><summary><b>Navigation bindings</b></summary>

| Input                        | Action                                                                                          |
| ---------------------------- | ----------------------------------------------------------------------------------------------- |
| `Mod` + arrow                | Focus nearest window in direction; scrolls it just in within a cluster, centers it from another |
| 4-finger swipe               | Focus nearest window (natural direction)                                                        |
| `Mod+Ctrl` + LMB drag        | Focus nearest window (natural direction)                                                        |
| `Alt-Tab` / `Alt-Shift-Tab`  | Cycle windows (MRU)                                                                             |
| 4-finger pinch in / `Mod+W`  | Zoom-to-fit (overview)                                                                          |
| 4-finger pinch out / `Mod+A` | Home toggle (origin and back)                                                                   |
| 4-finger hold / `Mod+X`      | Center and focus the window under the pointer                                                   |
| `Mod+C`                      | Center focused window                                                                           |
| `Mod+1-4`                    | Jump to bookmarked canvas position                                                              |
| `Mod+Shift+1-4`              | Save the current position as that bookmark                                                      |

All 4-finger navigation gestures also work as `Mod` + 3-finger for smaller
trackpads.

</details>

### Snapping

Move window with 3-finger doubletap-swipe or `Alt` + drag. Resize with `Alt` + 3-finger swipe. Snapping kicks in as edges approach each other. Drag past the viewport edge and the canvas auto-pans.

**Snapped windows form a cluster.** Neighbors stay visible at your view's edge for spatial context. Resizing and fitting keep the cluster intact, and `Shift` acts on the window alone; moving takes one window, and `Shift` carries the whole cluster. Shuffle a layout in one drag, resize a row of panes proportionally, or scope an overview to just the cluster (`Mod+Shift+W`). No explicit grouping to manage.

> [!TIP]
> While dragging a window, keyboard shortcuts still work. Use `Mod+1-4`
> to jump to a bookmark or `Mod+A` to go home — your held window comes with you.

Fit-window (`Mod+M`) is the maximize analogue — centers the viewport, resets
zoom to 1.0, and resizes the window to fill the screen, its snapped neighbors
moving out to stay attached. Toggle again to restore. Fullscreen (`Mod+F`)
fills the screen with the focused window until any canvas action — launching
an app, navigating — exits it.

<details><summary><b>Snapping &amp; window bindings</b></summary>

| Input                                     | Action                                |
| ----------------------------------------- | ------------------------------------- |
| 3-finger doubletap-swipe                  | Move window                           |
| `Alt` + LMB drag                          | Move window                           |
| `Alt+Shift` + LMB drag                    | Move snapped windows                  |
| `Alt` + 3-finger swipe                    | Resize snapped window                 |
| `Alt+Shift` + 3-finger swipe              | Resize window                         |
| `Alt` + RMB drag                          | Resize snapped window                 |
| `Alt+Shift` + RMB drag                    | Resize window                         |
| `Alt` + MMB click / `Mod+M`               | Fit snapped window (maximize/restore) |
| `Alt+Shift` + MMB click / `Mod+Shift+M`   | Fit window                            |
| `Mod` + MMB click                         | Fill free space (press again to undo) |
| `Mod` + 4-finger pinch in / `Mod+Shift+W` | Zoom-to-fit snapped windows           |
| `Mod+F`                                   | Toggle fullscreen                     |
| `Mod+Shift` + arrow                       | Move to the next snap stop            |

</details>

### Touchscreen

Everything works by touch too: pan and zoom the canvas, jump between windows, and
move or resize windows — even whole window groups — exactly as you would on a
trackpad.

<details><summary><b>Touch gestures</b></summary>

| Input                    | Action                      | Context   |
| ------------------------ | --------------------------- | --------- |
| 1-finger swipe           | Pan viewport                | on-canvas |
| 2-finger swipe           | Pan viewport                | on-canvas |
| 3-finger swipe           | Pan viewport                | anywhere  |
| 2-finger pinch           | Zoom                        | on-canvas |
| 3-finger pinch           | Zoom                        | anywhere  |
| 4-finger swipe           | Focus nearest window        | anywhere  |
| 4-finger pinch in / out  | Zoom-to-fit / home toggle   | anywhere  |
| 3-finger tap             | Center window               | anywhere  |
| 3-finger double-tap      | Fit snapped window          | on-window |
| 3-finger doubletap-swipe | Move window (hold: cluster) | on-window |
| 3-finger hold-swipe      | Resize snapped window       | on-window |

</details>

### Infinite background

The background is part of the canvas — it scrolls and zooms with the viewport,
not stuck to the screen.

Five modes:

- **`default`** — the built-in dot grid, what you get with no configuration.
- **`shader`** — procedural GLSL, animated or static, optionally sampling an image via `texture`. See [docs/shaders.md](docs/shaders.md) to write your own. Bundled shaders live in `extras/wallpapers/{static,animated,textured}/`.
- **`tile`** — PNG/JPG (single texture, tiled infinitely), or a tiled pyramidal TIFF for [gigapixel wallpapers](docs/gigapixel-wallpapers.md). Set `mirror_tile = true` to mirror-fold a non-seamless image so it tiles without seams (kaleidoscope look).
- **`wallpaper`** — single image scaled to cover the viewport, aspect-preserving (does not scroll/zoom) — a classic desktop wallpaper.
- **`none`** — no built-in background, so an external `wlr-layer-shell` wallpaper daemon (`swaybg`, `swww`, `mpvpaper` for live video) becomes the wallpaper instead.

```toml
[background]
type = "shader"
path = "~/.config/syndr/bg.glsl"
# texture = "~/Pictures/img.jpg"  # if it's a texture-based shader

# Or: type = "tile",      path = "~/Pictures/tile.png"
# Or: type = "tile",      path = "~/Pictures/world.tif"   # pyramidal TIFF
# Or: type = "wallpaper", path = "~/Pictures/wallpaper.jpg"
# Or: type = "none"                                       # external wallpaper daemon (swaybg/mpvpaper/…)
```

### Window rules

Match windows by `app_id` and/or `title` (glob patterns) and control position,
size, decorations, blur, opacity, key pass-through, and placement — fields
combine freely.

Two special placement modes: **`widget = true`** fixes a window to the canvas
(immovable, below normal windows, out of Alt-Tab — clocks, trays, and
layer-shell surfaces like waybar), or **`widget = "movable"`** if you still want
to drag and resize it by hand; **`pinned_to_screen = true`** fixes it to the
screen instead, so it ignores pan/zoom and floats above normal windows
(Picture-in-Picture, call toolbars) — toggleable live with `Mod+T`.

```toml
# Frosted-glass terminal
[[window_rules]]
app_id = "Alacritty"
opacity = 0.85
blur = true

# Desktop widget — pinned to the canvas, borderless
[[window_rules]]
app_id = "my-clock"
position = [50, 50]
widget = true
decoration = "none"
```

> [!TIP]
> To find a window's `app_id` or `title`, run `syndr msg state` — it lists
> every open window with its app ID, title, position, and size.

See [docs/window-rules.md](docs/window-rules.md) for more details.

### Multi-monitor

Multiple monitors are independent viewports on the same canvas. An outline on each monitor shows where the
other monitors' viewports are. Cursor crosses between monitors freely; dragged
windows teleport to the target viewport's canvas position.

Each output picks its preferred mode at the highest refresh rate unless you set one. Per output you can
set the mode, a fractional scale (rounded to a value that stays pixel-crisp), position, transform,
variable refresh rate (`vrr = "off" | "on" | "fullscreen"`) and 10-bit colour (`bit_depth = 10`). An
`[[outputs]]` entry may name the connector (`DP-1`) or the monitor itself (`"make model serial"`, as the
startup log prints it), so a profile follows the screen to any port. Explicit sync
(`linux-drm-syncobj-v1`, `[backend] explicit_sync`) is on where the driver supports it, which keeps
NVIDIA free of the old implicit-sync stutter. A monitor can also be switched off without unplugging it
(`enabled = false`, `syndr msg output DP-2 toggle` or `wlr-randr --off`): its windows move to the others
and its CRTC is freed, so a slow side screen can be parked while a game runs with VRR on the fast one.
See `[[outputs]]` and `[backend]` in [docs/config.md](docs/config.md).

<details><summary><b>Multi-monitor bindings</b></summary>

| Input             | Action                         |
| ----------------- | ------------------------------ |
| `Mod+Alt` + arrow | Send window to adjacent output |

</details>

### Panels, docks & taskbars

Layer shell surfaces (waybar, fuzzel, mako) work as expected. Docks and taskbars
see every window — click one and the viewport pans to it and centers it.
Bookmarks are exported as workspaces over `ext-workspace-v1` — bars that support
it can list them and click to jump. It's an export for tooling, not real
workspaces; syndr is still one canvas.

### Window suspend & session restore

Close a window and leave a placeholder behind instead of losing it:
`suspend-window` (`Mod+Shift+Q`) swaps the window for a compositor-drawn
stand-in at the same canvas spot — press `Enter` or click its name to bring the
app right back, in the same place. `suspend_on_close` does this automatically
for every client-initiated close. `[session].restore_windows` keeps your whole
canvas saved as you work and restores it on the next start (dormant by default,
or relaunched with `restore_windows = "relaunch"`), with `restore_camera`
bringing each output's view back too.

See [docs/session.md](docs/session.md).

### Everything else

- New window placement: snapped adjacent to whatever is in view (default), in viewport center, or under cursor
- Click-to-focus (default) or focus-follows-mouse (sloppy focus)
- Hot corners: any keybinding action fires when the cursor reaches a screen corner, configured per monitor
- Cursor edge-pan: push the pointer against a screen edge and the viewport pans, toggled with the `toggle-cursor-pan` action
- Session lock and idle notification
- Screen capture: screencasting (OBS, Firefox, Discord) and screenshots, incl. built-in [canvas/DPI capture](docs/ipc.md#screenshots)
- 40+ Wayland protocols
- [IPC control](docs/ipc.md): script the compositor over a Unix socket with `syndr msg` (full command/flag reference: [docs/cli.md](docs/cli.md))

## Install

**xcyOS:** syndr is the default desktop and is already installed. On a system that started with
another desktop, `sudo xbps-install xcyos-syndr` adds the full desktop, or `xbps-install syndr` the
compositor alone.

**Void Linux:** the template lives in [xcyOS/pkgs](https://github.com/xcyOS/pkgs) (`srcpkgs/syndr`);
build it with `xbps-src pkg syndr`.

### Build from source

Requires Rust 1.88+ (edition 2024) and these development packages:

| distribution | packages |
| --- | --- |
| Void / xcyOS | `eudev-libudev-devel libxkbcommon-devel libinput-devel libgbm-devel libdisplay-info-devel libseat-devel pixman-devel wayland-devel` |
| Fedora | `libseat-devel libdisplay-info-devel libinput-devel mesa-libgbm-devel libxkbcommon-devel` |
| Debian / Ubuntu | `libseat-dev libdisplay-info-dev libinput-dev libudev-dev libgbm-dev libxkbcommon-dev libwayland-dev` |
| Arch | `libdisplay-info libinput seatd mesa libxkbcommon` |

Then build and install:

```bash
git clone https://github.com/xcyOS/syndr.git
cd syndr
make build
sudo make install            # SYSTEMD=1 also installs the systemd user units
```

To uninstall, run `sudo make uninstall` from the repository.

### Running

syndr auto-detects whether it's running nested (inside an existing Wayland
session) or on real hardware (from a TTY). Just run `syndr`. For display
manager integration, select "syndr" from the session menu.

`mod` is Super by default. The terminal is `$TERMINAL`, else the first of foot,
alacritty, ptyxis, kitty, wezterm, gnome-terminal, konsole; the launcher is
`$LAUNCHER`, else the first of fuzzel, wofi, rofi, bemenu-run, wmenu-run,
tofi-drun, mew-run. Both are overridable in config.

| Shortcut           | Action        |
| ------------------ | ------------- |
| `mod+return`       | Open terminal |
| `mod+d`            | Open launcher |
| `mod+q`            | Close window  |
| `mod+l`            | Lock screen   |
| `mod+ctrl+shift+q` | Quit          |

Feature-specific bindings (navigation, zoom, snap) are in their respective sections above.

Nested sessions don't save or restore [state](docs/session.md#nested-sessions)
unless you pass `--session-file <path>`.

> [!TIP]
> On xcyOS and Void (runit), `syndr-session` runs syndr directly inside a D-Bus session and logs go to stderr (the display manager or `xcyos-session` keeps them). It joins the bus of Turnstile's dbus user service when that one answers at `$XDG_RUNTIME_DIR/bus`, and starts its own otherwise. Seat and power go through elogind (`loginctl poweroff`, `loginctl suspend`), so nothing in the session needs systemd, and syndr starts the XDG autostart entries itself (`xdg_autostart`), which a systemd generator would do elsewhere. On a systemd distro, `make install SYSTEMD=1` installs the user units and the session then runs as `syndr.service`: view logs with `journalctl --user -u syndr.service`.

> **Hybrid graphics:** syndr drives the system's primary GPU unless the session pins another: `SYNDR_DRM_DEVICE=/dev/dri/cardN`, or the first entry of `WLR_DRM_DEVICES` / `AQ_DRM_DEVICES` (what `xcy gpu mode performance` sets). A pinned GPU without a connected display falls back to the others.

### Optional runtime dependencies

Each of these enables or improves a feature:

- `xwayland-satellite` (≥ 0.7) — X11 app support (see below).
- `xdg-desktop-portal` + `xdg-desktop-portal-wlr` (≥ 0.8.0) or `xdg-desktop-portal-cosmic` — screencasting, and screenshot apps that go through the portal (e.g. Flameshot). wlr needs a dmenu-style picker in `$PATH` (`wmenu`/`wofi`/`rofi`/`bemenu`/`mew`/`fuzzel`) to choose what to share.
- `grim` + `slurp` — screenshots (+ cropping to region).
- `adwaita-fonts` — renders SSD title bars in `Adwaita Sans` to match GTK apps; without it a generic sans-serif is substituted. Font, size, weight, and alignment are configurable under `[decorations]`.
- A cursor theme — most desktops set one up already; on a bare install syndr falls back to a basic built-in arrow.

**X11 apps** run through [xwayland-satellite](https://github.com/Supreeeme/xwayland-satellite),
which syndr spawns at startup, exporting `DISPLAY=:N` so X11 clients connect
transparently — no extra config beyond having the binary in `$PATH`.

- **xcyOS / Void:** `sudo xbps-install xwayland-satellite` (the xcyOS desktop pulls it in)
- **Arch / Fedora:** the `xwayland-satellite` package
- **Debian/Ubuntu:** not yet packaged — `cargo install --locked xwayland-satellite`

If satellite isn't found at startup, syndr logs a warning and continues without
X11 support. You can override the binary path or disable the integration in
[`config.reference.toml`](config.reference.toml) under `[xwayland]`.

## Configuration

Config file: `~/.config/syndr/config.toml` (respects `XDG_CONFIG_HOME`). Without one, syndr reads the system file `syndr/config.toml` from `$XDG_CONFIG_DIRS` (default `/etc/xdg/syndr/config.toml`), which is where xcyOS ships its session defaults. Creating the user file takes over at once.

```bash
mkdir -p ~/.config/syndr
cp /usr/share/syndr/config.reference.toml ~/.config/syndr/config.toml   # /usr/local/share after make install
```

Settings apps never rewrite your file: they write `~/.config/syndr/settings.toml`, which syndr merges
over `config.toml` key by key and applies at once (`syndr msg settings get|set|reset`; yarro's
compositor and screens pages use it). Delete a key there to fall back to your config.

Missing file uses built-in defaults. Partial configs merge with defaults —
only specify what you want to change. Use `"none"` to unbind a default binding.
Validate without starting: `syndr --check-config`.

```toml
# Launch programs at startup
autostart = ["waybar", "swaync", "swayosd-server"]
```

Every option is documented in **[docs/config.md](docs/config.md)**, generated
from [`config.reference.toml`](config.reference.toml).

## Shells and setups

**[yarro](https://github.com/xcyOS/yarro)** is syndr's own shell, and the one an xcyOS session
starts. It reads windows, focus and the keyboard layout from syndr's IPC, and writes its key
bindings and display, scale, VRR and colour-depth changes into syndr's `settings.toml` (see
[docs/ipc.md](docs/ipc.md)). Other shells are optional choices in `xcy shell`: DankMaterialShell
and Noctalia work on syndr through `wlr-layer-shell`, and a classic Waybar + dunst + fuzzel setup
is the fallback.

**[`extras/`](extras/)** holds the GLSL shader wallpapers (installed to
`/usr/share/syndr/wallpapers`) and two helper scripts, `syndr-decal` and `syndr-summon`
([docs/window-rules.md](docs/window-rules.md)).

**Or assemble your own** from standard Wayland tools: waybar (bar), fuzzel or wofi (launcher), mako
or swaync (notifications), swaylock and swayidle (lock and idle), swayosd (OSD), wlr-randr or
wdisplays (outputs).

## Upstream and credits

- [driftwm](https://github.com/malbiruk/driftwm) by Klim Kostiuk and contributors: the compositor syndr is forked from (GPL-3.0-or-later).
- [smithay](https://github.com/Smithay/smithay), and ideas from [vxwm](https://codeberg.org/wh1tepearl/vxwm) and [niri](https://github.com/YaLTeR/niri), as upstream credits them.
- Support the original author: see the [driftwm README](https://github.com/malbiruk/driftwm#readme).

## License

GPL-3.0-or-later, as upstream. The original copyright stays with Klim Kostiuk; changes made for xcyOS are
copyright the xcyOS Project. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
