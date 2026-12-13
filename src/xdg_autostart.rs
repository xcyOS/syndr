//! XDG autostart (`~/.config/autostart`, `/etc/xdg/autostart`) for sessions
//! no systemd user manager runs: runit on Void and xcyOS, OpenRC, a bare
//! TTY. Under systemd its generator starts these entries, so syndr leaves
//! them alone there unless told otherwise (`xdg_autostart`).

use std::path::{Path, PathBuf};

/// The `xdg_autostart` setting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum XdgAutostart {
    /// Start the entries unless systemd is the init (its generator does it).
    #[default]
    Auto,
    On,
    Off,
}

impl XdgAutostart {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "auto" => Some(Self::Auto),
            "on" => Some(Self::On),
            "off" => Some(Self::Off),
            _ => None,
        }
    }

    /// Whether syndr starts the entries, given whether systemd runs the
    /// machine (`/run/systemd/system`, sd_booted's test).
    pub fn wanted(self, systemd: bool) -> bool {
        match self {
            Self::Auto => !systemd,
            Self::On => true,
            Self::Off => false,
        }
    }
}

/// The autostart directories, most important first: `$XDG_CONFIG_HOME`
/// (else `~/.config`), then each of `$XDG_CONFIG_DIRS` (else `/etc/xdg`).
pub fn dirs(
    config_home: Option<&str>,
    home: Option<&str>,
    config_dirs: Option<&str>,
) -> Vec<PathBuf> {
    let mut v = Vec::new();
    let user = config_home
        .filter(|d| d.starts_with('/'))
        .map(PathBuf::from)
        .or_else(|| {
            home.filter(|h| h.starts_with('/'))
                .map(|h| Path::new(h).join(".config"))
        });
    if let Some(u) = user {
        v.push(u.join("autostart"));
    }
    let system = config_dirs.filter(|d| !d.is_empty()).unwrap_or("/etc/xdg");
    v.extend(
        system
            .split(':')
            .filter(|d| d.starts_with('/'))
            .map(|d| Path::new(d).join("autostart")),
    );
    v
}

/// One entry to start.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// The file name, the key an earlier directory overrides by.
    pub file: String,
    pub argv: Vec<String>,
}

/// The `[Desktop Entry]` group's keys of one file (pure).
fn keys(text: &str) -> Vec<(String, String)> {
    let mut inside = false;
    let mut out = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == "[Desktop Entry]";
            continue;
        }
        if !inside || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            out.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    out
}

/// Whether a `;`-list names `desktop` (case as written; XDG names are
/// compared exactly, `XDG_CURRENT_DESKTOP` may hold several).
fn names(list: &str, desktops: &[&str]) -> bool {
    list.split(';')
        .any(|d| !d.is_empty() && desktops.contains(&d))
}

/// What one file starts in this session (pure): `None` when it is hidden,
/// disabled, meant for other desktops, or its program is missing.
pub fn entry(
    file: &str,
    text: &str,
    desktops: &[&str],
    in_path: &dyn Fn(&str) -> bool,
) -> Option<Entry> {
    let k = keys(text);
    let get = |key: &str| k.iter().find(|(n, _)| n == key).map(|(_, v)| v.as_str());
    if get("Type").is_some_and(|t| t != "Application")
        || get("Hidden") == Some("true")
        || get("X-GNOME-Autostart-enabled") == Some("false")
        || get("OnlyShowIn").is_some_and(|l| !names(l, desktops))
        || get("NotShowIn").is_some_and(|l| names(l, desktops))
    {
        return None;
    }
    if let Some(t) = get("TryExec").filter(|t| !t.is_empty()) {
        let found = if t.starts_with('/') {
            Path::new(t).is_file()
        } else {
            in_path(t)
        };
        if !found {
            return None;
        }
    }
    let argv = crate::desktop_entry::exec_argv(get("Exec")?);
    (!argv.is_empty()).then(|| Entry {
        file: file.to_string(),
        argv,
    })
}

/// Every entry to start from `dirs` (earlier directories win by file name).
pub fn entries(dirs: &[PathBuf], desktops: &[&str], in_path: &dyn Fn(&str) -> bool) -> Vec<Entry> {
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(d) else {
            continue;
        };
        let mut files: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "desktop"))
            .collect();
        files.sort();
        for p in files {
            let Some(name) = p.file_name().and_then(|n| n.to_str()).map(str::to_string) else {
                continue;
            };
            if seen.contains(&name) {
                continue;
            }
            seen.push(name.clone());
            // a file an earlier directory has still overrides a later one
            // when it hides the entry, so the name is seen either way
            if let Some(e) = std::fs::read_to_string(&p)
                .ok()
                .and_then(|t| entry(&name, &t, desktops, in_path))
            {
                out.push(e);
            }
        }
    }
    out
}

/// An argv as one `sh -c` line.
pub fn shell_line(argv: &[String]) -> String {
    argv.iter()
        .map(|a| {
            if !a.is_empty()
                && a.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_./:@%+=,".contains(c))
            {
                a.clone()
            } else {
                format!("'{}'", a.replace('\'', "'\\''"))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none(_: &str) -> bool {
        false
    }

    #[test]
    fn auto_leaves_the_entries_to_systemd() {
        assert!(XdgAutostart::Auto.wanted(false));
        assert!(!XdgAutostart::Auto.wanted(true));
        assert!(XdgAutostart::On.wanted(true));
        assert!(!XdgAutostart::Off.wanted(false));
        assert_eq!(XdgAutostart::parse("auto"), Some(XdgAutostart::Auto));
        assert_eq!(XdgAutostart::parse("yes"), None);
    }

    #[test]
    fn directories_follow_the_base_directory_spec() {
        assert_eq!(
            dirs(None, Some("/home/a"), None),
            [
                PathBuf::from("/home/a/.config/autostart"),
                PathBuf::from("/etc/xdg/autostart")
            ]
        );
        assert_eq!(
            dirs(
                Some("/c"),
                Some("/home/a"),
                Some("/etc/xdg/xcyos:/etc/xdg:rel")
            ),
            [
                PathBuf::from("/c/autostart"),
                PathBuf::from("/etc/xdg/xcyos/autostart"),
                PathBuf::from("/etc/xdg/autostart")
            ]
        );
    }

    #[test]
    fn hidden_disabled_and_foreign_entries_stay_off() {
        let d = ["syndr"];
        let e = |t: &str| entry("x.desktop", t, &d, &none);
        assert_eq!(
            e("[Desktop Entry]\nType=Application\nExec=nm-applet --indicator %U\n").map(|e| e.argv),
            Some(vec!["nm-applet".to_string(), "--indicator".to_string()])
        );
        assert!(e("[Desktop Entry]\nExec=a\nHidden=true\n").is_none());
        assert!(e("[Desktop Entry]\nExec=a\nX-GNOME-Autostart-enabled=false\n").is_none());
        assert!(e("[Desktop Entry]\nExec=a\nOnlyShowIn=GNOME;KDE;\n").is_none());
        assert!(e("[Desktop Entry]\nExec=a\nOnlyShowIn=GNOME;syndr;\n").is_some());
        assert!(e("[Desktop Entry]\nExec=a\nNotShowIn=syndr;\n").is_none());
        assert!(e("[Desktop Entry]\nExec=a\nTryExec=not-installed\n").is_none());
        assert!(e("[Desktop Entry]\nType=Link\nURL=x\n").is_none());
        assert!(e("[Other]\nExec=a\n").is_none());
    }

    #[test]
    fn the_users_file_overrides_the_systems() {
        let root = std::env::temp_dir().join(format!("syndr-xdg-autostart-{}", std::process::id()));
        let (user, sys) = (root.join("u"), root.join("s"));
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(&sys).unwrap();
        std::fs::write(sys.join("a.desktop"), "[Desktop Entry]\nExec=a\n").unwrap();
        std::fs::write(sys.join("b.desktop"), "[Desktop Entry]\nExec=b\n").unwrap();
        std::fs::write(
            user.join("a.desktop"),
            "[Desktop Entry]\nExec=a\nHidden=true\n",
        )
        .unwrap();
        std::fs::write(user.join("c.desktop"), "[Desktop Entry]\nExec=c 'x y'\n").unwrap();
        let got = entries(&[user, sys], &["syndr"], &none);
        let _ = std::fs::remove_dir_all(&root);
        let files: Vec<&str> = got.iter().map(|e| e.file.as_str()).collect();
        assert_eq!(files, ["c.desktop", "b.desktop"]);
    }

    #[test]
    fn a_shell_line_keeps_arguments_whole() {
        let a = |v: &[&str]| shell_line(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(a(&["nm-applet", "--indicator"]), "nm-applet --indicator");
        assert_eq!(a(&["app", "a b", "it's"]), "app 'a b' 'it'\\''s'");
    }
}
