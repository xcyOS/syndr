//! `syndr msg settings` and `syndr msg outputs`: settings apps change syndr
//! through settings.toml, never config.toml, and see outputs with their
//! scale facts.

use std::path::PathBuf;

use super::Fixture;
use crate::ipc::dispatch;
use crate::ipc::protocol::{Request, Response, SettingChange, SettingsRequest};
use syndr::config::layers::Source;

struct Files {
    dir: PathBuf,
    config: PathBuf,
    layer: PathBuf,
}

impl Files {
    fn new(tag: &str, config: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("syndr-ipc-settings-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let files = Files {
            config: dir.join("config.toml"),
            layer: dir.join("settings.toml"),
            dir,
        };
        std::fs::write(&files.config, config).unwrap();
        files
    }

    fn attach(&self, f: &mut Fixture) {
        f.state().config_files_override = Some((self.config.clone(), self.layer.clone()));
        f.state().reload_config();
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn settings(f: &mut Fixture, request: SettingsRequest) -> Result<Response, String> {
    dispatch(Request::Settings(request), f.state())
}

fn set(f: &mut Fixture, key: &str, value: serde_json::Value) -> Result<Response, String> {
    settings(
        f,
        SettingsRequest::Set {
            key: key.into(),
            value,
        },
    )
}

#[test]
fn set_writes_the_layer_applies_it_and_leaves_config_toml_alone() {
    let mut f = Fixture::new();
    let files = Files::new("set", "# my own notes\n[snap]\ngap = 8.0\n");
    files.attach(&mut f);
    assert_eq!(f.state().config.snap_gap, 8.0);

    let reply = set(&mut f, "snap.gap", serde_json::json!(20.0)).unwrap();
    let Response::Setting(e) = reply else {
        panic!("{reply:?}")
    };
    assert_eq!(
        (e.value, e.source),
        (serde_json::json!(20.0), Source::Settings)
    );
    assert_eq!(f.state().config.snap_gap, 20.0, "applied at once");
    assert_eq!(
        std::fs::read_to_string(&files.config).unwrap(),
        "# my own notes\n[snap]\ngap = 8.0\n",
        "config.toml untouched"
    );

    let reply = settings(
        &mut f,
        SettingsRequest::Reset {
            key: "snap.gap".into(),
        },
    )
    .unwrap();
    let Response::Setting(e) = reply else {
        panic!("{reply:?}")
    };
    assert_eq!(e.source, Source::Config);
    assert_eq!(f.state().config.snap_gap, 8.0);
    assert!(!files.layer.exists(), "an empty layer leaves no file");
}

#[test]
fn apply_changes_several_keys_in_one_reload_or_none() {
    let mut f = Fixture::new();
    let files = Files::new("apply", "[snap]\ngap = 8.0\n");
    files.attach(&mut f);
    let change = |key: &str, value: Option<serde_json::Value>| SettingChange {
        key: key.into(),
        value,
    };

    let reply = settings(
        &mut f,
        SettingsRequest::Apply {
            changes: vec![
                change("snap.gap", Some(serde_json::json!(20.0))),
                change("focus_follows_mouse", Some(serde_json::json!(true))),
            ],
        },
    )
    .unwrap();
    let Response::Settings(list) = reply else {
        panic!("{reply:?}")
    };
    assert_eq!(list.len(), 2);
    assert_eq!(f.state().config.snap_gap, 20.0);
    assert!(f.state().config.focus_follows_mouse);

    let layer = std::fs::read_to_string(&files.layer).unwrap();
    let refused = settings(
        &mut f,
        SettingsRequest::Apply {
            changes: vec![
                change("snap.gap", None),
                change("snap.nope", Some(serde_json::json!(1))),
            ],
        },
    );
    assert!(refused.is_err());
    assert_eq!(std::fs::read_to_string(&files.layer).unwrap(), layer);
    assert_eq!(f.state().config.snap_gap, 20.0, "nothing applied");
}

#[test]
fn bad_values_are_refused_and_nothing_is_written() {
    let mut f = Fixture::new();
    let files = Files::new("bad", "");
    files.attach(&mut f);
    assert!(set(&mut f, "snap.gap", serde_json::json!("wide")).is_err());
    assert!(set(&mut f, "no.such.key", serde_json::json!(1)).is_err());
    assert!(set(&mut f, "outputs.HDMI-A-1.vrr", serde_json::json!("always")).is_err());
    assert!(!files.layer.exists());
}

#[test]
fn an_output_scale_set_through_settings_reaches_the_output_crisply() {
    let mut f = Fixture::new();
    let output = f.add_output(1, (2560, 1440));
    let files = Files::new("scale", "");
    files.attach(&mut f);
    let name = output.name();

    // 1.3 has no whole logical size on 2560x1440; the nearest that does is used.
    set(
        &mut f,
        &format!("outputs.{name}.scale"),
        serde_json::json!(1.3),
    )
    .unwrap();
    let scale = output.current_scale().fractional_scale();
    assert!(
        (2560.0 / scale).fract() == 0.0 && (1440.0 / scale).fract() == 0.0,
        "{scale}"
    );
    assert!((scale - 1.3).abs() <= 0.05 + 1e-9);

    let Ok(Response::Outputs(outs)) = dispatch(Request::Outputs, f.state()) else {
        panic!("no Outputs reply")
    };
    let o = outs.iter().find(|o| o.name == name).unwrap();
    assert_eq!(o.scale, scale);
    assert_eq!(
        o.logical_size,
        [(2560.0 / scale) as i32, (1440.0 / scale) as i32]
    );
    assert!(o.modes.iter().any(|m| m.current));
    assert_eq!(
        o.config_entry.as_deref(),
        Some(name.as_str()),
        "the entry the settings layer just made"
    );

    let Ok(Response::Settings(list)) = settings(&mut f, SettingsRequest::Get { key: None }) else {
        panic!("no Settings reply")
    };
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].key, format!("outputs.{name}.scale"));
    // A reload queues a "preferred" mode intent for the backend to drain; the
    // fixture has no backend.
    f.state().pending_mode_changes.clear();
}

#[test]
fn the_schema_reply_lists_documented_options() {
    let mut f = Fixture::new();
    let Ok(Response::SettingsSchema(schema)) = settings(&mut f, SettingsRequest::Schema) else {
        panic!("no schema")
    };
    assert!(schema.settings.iter().any(|s| s.key == "snap.gap"));
    for field in ["scale", "vrr", "bit_depth", "enabled"] {
        assert!(
            schema.output_fields.iter().any(|f| f.field == field),
            "{field}"
        );
    }
}
