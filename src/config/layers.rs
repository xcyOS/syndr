//! The settings layer: `settings.toml` beside `config.toml`, written by
//! settings apps (yarro) through `syndr msg settings`, merged over the
//! hand-written config. Keeping the two apart means a settings app never
//! rewrites a person's own file, comments and all, and a person can see at a
//! glance what the app changed (and delete it to undo everything).
//!
//! Merge rule: tables merge key by key, the layer winning; `[[outputs]]`
//! entries merge by `name`, so the app can set one monitor's scale without
//! restating the rest; any other value, arrays included, is replaced whole.

use std::path::{Path, PathBuf};

use ::toml::{Table, Value};

pub const SETTINGS_FILE: &str = "settings.toml";

const HEADER: &str = "\
# Written by syndr's settings interface (`syndr msg settings`, the yarro
# settings app). Values here override config.toml. Edit config.toml for your
# own settings; delete a line here (or this file) to undo the app's change.
";

/// `settings.toml` in the same directory as `config_path`.
pub fn settings_path_for(config_path: &Path) -> PathBuf {
    config_path
        .parent()
        .map(|dir| dir.join(SETTINGS_FILE))
        .unwrap_or_else(|| PathBuf::from(SETTINGS_FILE))
}

/// The settings layer for the active config: beside the user config path,
/// also when the config itself comes from the system tier.
pub fn settings_path() -> PathBuf {
    settings_path_for(&super::config_path())
}

/// What the hot-reload watch compares: each file's mtime, `None` when absent.
/// Per file, not the newest of the two: a config created with an older mtime
/// than the layer (`cp -p`, an unpacked dotfile) or a deleted config must
/// still reload.
pub type Stamp = [Option<std::time::SystemTime>; 2];

pub fn stamp(config_path: &Path, settings_path: &Path) -> Stamp {
    [config_path, settings_path].map(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
}

/// The config text with the settings layer applied, plus a warning when the
/// layer is present but unreadable or invalid (it is then left out, never
/// allowed to take the base config down with it). A missing base is empty.
pub fn read_layered(
    config_path: &Path,
    settings_path: &Path,
) -> std::io::Result<(String, Option<String>)> {
    let base = match std::fs::read_to_string(config_path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let layer = match std::fs::read_to_string(settings_path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((base, None)),
        Err(e) => {
            return Ok((
                base,
                Some(format!(
                    "settings: failed to read {}: {e}",
                    settings_path.display()
                )),
            ));
        }
    };
    match merge(&base, &layer) {
        Ok(merged) => Ok((merged, None)),
        Err(MergeError::Layer(e)) => Ok((
            base,
            Some(format!(
                "settings: {} ignored: {e}",
                settings_path.display()
            )),
        )),
        // The base's own parse error surfaces through the normal config path.
        Err(MergeError::Base(_)) => Ok((base, None)),
    }
}

#[derive(Debug)]
pub enum MergeError {
    Base(String),
    Layer(String),
}

/// `layer` merged over `base`, both TOML text.
pub fn merge(base: &str, layer: &str) -> Result<String, MergeError> {
    let mut base: Table = ::toml::from_str(base).map_err(|e| MergeError::Base(e.to_string()))?;
    let layer: Table = ::toml::from_str(layer).map_err(|e| MergeError::Layer(e.to_string()))?;
    merge_table(&mut base, layer, true);
    ::toml::to_string(&base).map_err(|e| MergeError::Layer(e.to_string()))
}

fn merge_table(into: &mut Table, from: Table, top: bool) {
    for (key, value) in from {
        match (into.get_mut(&key), value) {
            (Some(Value::Table(a)), Value::Table(b)) => merge_table(a, b, false),
            (Some(Value::Array(a)), Value::Array(b)) if top && key == "outputs" => {
                merge_outputs(a, b)
            }
            (_, value) => {
                into.insert(key, value);
            }
        }
    }
}

fn merge_outputs(into: &mut Vec<Value>, from: Vec<Value>) {
    for entry in from {
        let name = entry.get("name").and_then(Value::as_str).map(str::to_owned);
        let existing = name.as_deref().and_then(|name| {
            into.iter_mut()
                .find(|e| e.get("name").and_then(Value::as_str) == Some(name))
        });
        match (existing, entry) {
            (Some(Value::Table(a)), Value::Table(b)) => merge_table(a, b, false),
            (_, entry) => into.push(entry),
        }
    }
}

/// A place in the config a setting lives at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingKey {
    /// `section.sub.key`, as the reference documents it.
    Path(Vec<String>),
    /// A field of the `[[outputs]]` entry named `name` (a connector or a
    /// monitor identity, which may itself hold dots).
    Output { name: String, field: String },
}

impl SettingKey {
    /// `outputs.<name>.<field>` names an output field (the name is whatever
    /// lies between the first and the last dot); anything else is a dotted
    /// path.
    pub fn parse(key: &str) -> Result<Self, String> {
        if key.is_empty() || key.starts_with('.') || key.ends_with('.') {
            return Err(format!("bad setting key '{key}'"));
        }
        if let Some(rest) = key.strip_prefix("outputs.") {
            let Some((name, field)) = rest.rsplit_once('.') else {
                return Err(format!("'{key}': use outputs.<name>.<field>"));
            };
            if name.is_empty() || field.is_empty() {
                return Err(format!("'{key}': use outputs.<name>.<field>"));
            }
            return Ok(SettingKey::Output {
                name: name.into(),
                field: field.into(),
            });
        }
        let parts: Vec<String> = key.split('.').map(str::to_owned).collect();
        if parts.iter().any(String::is_empty) {
            return Err(format!("bad setting key '{key}'"));
        }
        Ok(SettingKey::Path(parts))
    }
}

impl std::fmt::Display for SettingKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SettingKey::Path(parts) => write!(f, "{}", parts.join(".")),
            SettingKey::Output { name, field } => write!(f, "outputs.{name}.{field}"),
        }
    }
}

/// Read a key's value out of TOML text, if set there.
pub fn lookup(text: &str, key: &SettingKey) -> Option<Value> {
    let table: Table = ::toml::from_str(text).ok()?;
    match key {
        SettingKey::Path(parts) => {
            let (last, dirs) = parts.split_last()?;
            let mut t = &table;
            for d in dirs {
                t = t.get(d)?.as_table()?;
            }
            t.get(last).cloned()
        }
        SettingKey::Output { name, field } => table
            .get("outputs")?
            .as_array()?
            .iter()
            .find(|e| e.get("name").and_then(Value::as_str) == Some(name))?
            .get(field)
            .cloned(),
    }
}

/// The layer text with `key` set to `value` (or removed, for `None`). Empty
/// tables and output entries left with only a name are dropped, so a reset
/// leaves no trace.
pub fn edit_layer(layer: &str, key: &SettingKey, value: Option<Value>) -> Result<String, String> {
    let mut table: Table = ::toml::from_str(layer).map_err(|e| format!("{SETTINGS_FILE}: {e}"))?;
    match key {
        SettingKey::Path(parts) => set_path(&mut table, parts, value)?,
        SettingKey::Output { name, field } => {
            if field == "name" {
                return Err("an output's name is its key, not a setting".into());
            }
            let outputs = table
                .entry("outputs")
                .or_insert_with(|| Value::Array(Vec::new()));
            let Value::Array(outputs) = outputs else {
                return Err(format!("{SETTINGS_FILE}: outputs is not a list"));
            };
            let pos = outputs
                .iter()
                .position(|e| e.get("name").and_then(Value::as_str) == Some(name));
            let pos = match (pos, &value) {
                (Some(p), _) => p,
                (None, None) => return render(table),
                (None, Some(_)) => {
                    let mut entry = Table::new();
                    entry.insert("name".into(), Value::String(name.clone()));
                    outputs.push(Value::Table(entry));
                    outputs.len() - 1
                }
            };
            let Some(entry) = outputs[pos].as_table_mut() else {
                return Err(format!("{SETTINGS_FILE}: outputs entry is not a table"));
            };
            match value {
                Some(v) => {
                    entry.insert(field.clone(), v);
                }
                None => {
                    entry.remove(field);
                }
            }
            if entry.len() <= 1 {
                outputs.remove(pos);
            }
            if outputs.is_empty() {
                table.remove("outputs");
            }
        }
    }
    render(table)
}

fn set_path(table: &mut Table, parts: &[String], value: Option<Value>) -> Result<(), String> {
    let (first, rest) = parts.split_first().ok_or("empty key")?;
    if rest.is_empty() {
        match value {
            Some(v) => {
                table.insert(first.clone(), v);
            }
            None => {
                table.remove(first);
            }
        }
        return Ok(());
    }
    if value.is_none() && !table.contains_key(first) {
        return Ok(());
    }
    let child = table
        .entry(first.clone())
        .or_insert_with(|| Value::Table(Table::new()));
    let Value::Table(child) = child else {
        return Err(format!("'{first}' is a value, not a section"));
    };
    set_path(child, rest, value)?;
    if child.is_empty() {
        table.remove(first);
    }
    Ok(())
}

fn render(table: Table) -> Result<String, String> {
    if table.is_empty() {
        return Ok(String::new());
    }
    let body = ::toml::to_string(&table).map_err(|e| e.to_string())?;
    Ok(format!("{HEADER}\n{body}"))
}

/// Where a setting's effective value comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Default,
    /// The hand-written config.toml (or the system tier).
    Config,
    /// The settings layer.
    Settings,
}

/// One setting's effective value.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Effective {
    pub key: String,
    pub value: serde_json::Value,
    pub source: Source,
}

fn known_key(key: &SettingKey) -> Result<(), String> {
    let schema = super::schema::schema();
    let known = match key {
        SettingKey::Path(parts) => {
            let dotted = parts.join(".");
            schema.settings.iter().any(|s| s.key == dotted)
                // A binding or bookmark of the user's own: any key under a
                // section whose documented keys are bindings or a table.
                || parts.len() > 1 && {
                    let section = parts[..parts.len() - 1].join(".");
                    schema.settings.iter().any(|s| {
                        s.section == section
                            && matches!(s.kind, super::schema::Kind::Binding)
                    }) || section == "navigation.bookmarks" || section == "env"
                }
        }
        SettingKey::Output { field, .. } => schema.output_fields.iter().any(|f| &f.field == field),
    };
    if known {
        Ok(())
    } else {
        Err(format!(
            "unknown setting '{key}' (see `syndr msg settings schema`)"
        ))
    }
}

fn json_to_toml(value: serde_json::Value) -> Result<Value, String> {
    if value.is_null() {
        return Err("null is not a value; use reset to clear a setting".into());
    }
    serde_json::from_value::<Value>(value).map_err(|e| format!("not a config value: {e}"))
}

/// The settings layer after setting (`Some`) or resetting (`None`) `key`,
/// checked against the merged config: an unknown key, a value the config
/// rejects outright, or one that adds a warning is refused and nothing
/// changes. Returns the new layer text.
pub fn apply_setting(
    base: &str,
    layer: &str,
    key: &str,
    value: Option<serde_json::Value>,
) -> Result<String, String> {
    apply_settings(base, layer, vec![(key.to_string(), value)])
}

/// [`apply_setting`] for several keys at once, checked together: a display
/// change (mode, scale and position) lands as one config, never as a run of
/// half-applied layouts. Any refused change refuses them all.
pub fn apply_settings(
    base: &str,
    layer: &str,
    changes: Vec<(String, Option<serde_json::Value>)>,
) -> Result<String, String> {
    let mut new_layer = layer.to_string();
    for (key, value) in changes {
        let parsed = SettingKey::parse(&key)?;
        known_key(&parsed)?;
        let value = value
            .map(json_to_toml)
            .transpose()
            .map_err(|e| format!("{key}: {e}"))?;
        new_layer = edit_layer(&new_layer, &parsed, value)?;
    }
    let warnings_of = |layer: &str| -> Result<Vec<String>, String> {
        let merged = merge(base, layer).map_err(|e| match e {
            MergeError::Base(e) => format!("config.toml does not parse: {e}"),
            MergeError::Layer(e) => format!("{SETTINGS_FILE}: {e}"),
        })?;
        super::Config::from_toml_collect(&merged)
            .map(|(_, w)| w)
            .map_err(|e| format!("rejected: {e}"))
    };
    let before = warnings_of(layer).unwrap_or_default();
    let after = warnings_of(&new_layer)?;
    if let Some(new) = after.iter().find(|w| !before.contains(w)) {
        return Err(format!("rejected: {new}"));
    }
    Ok(new_layer)
}

/// The effective value of `key` and where it comes from.
pub fn effective(base: &str, layer: &str, key: &str) -> Result<Effective, String> {
    let parsed = SettingKey::parse(key)?;
    known_key(&parsed)?;
    let to_json = |v: Value| serde_json::to_value(v).unwrap_or(serde_json::Value::Null);
    if let Some(v) = lookup(layer, &parsed) {
        return Ok(Effective {
            key: key.into(),
            value: to_json(v),
            source: Source::Settings,
        });
    }
    if let Some(v) = lookup(base, &parsed) {
        return Ok(Effective {
            key: key.into(),
            value: to_json(v),
            source: Source::Config,
        });
    }
    let default = match &parsed {
        SettingKey::Path(_) => super::schema::schema()
            .settings
            .into_iter()
            .find(|s| s.key == key)
            .map(|s| s.default)
            .unwrap_or(serde_json::Value::Null),
        SettingKey::Output { .. } => serde_json::Value::Null,
    };
    Ok(Effective {
        key: key.into(),
        value: default,
        source: Source::Default,
    })
}

/// Every key the settings layer sets, flattened.
pub fn layer_keys(layer: &str) -> Vec<String> {
    let Ok(table) = ::toml::from_str::<Table>(layer) else {
        return Vec::new();
    };
    let mut keys = Vec::new();
    fn walk(prefix: &str, t: &Table, keys: &mut Vec<String>) {
        for (k, v) in t {
            let key = if prefix.is_empty() {
                k.clone()
            } else {
                format!("{prefix}.{k}")
            };
            match v {
                Value::Table(child) => walk(&key, child, keys),
                Value::Array(entries) if key == "outputs" => {
                    for e in entries {
                        let Some(e) = e.as_table() else { continue };
                        let Some(name) = e.get("name").and_then(Value::as_str) else {
                            continue;
                        };
                        keys.extend(
                            e.keys()
                                .filter(|f| *f != "name")
                                .map(|f| format!("outputs.{name}.{f}")),
                        );
                    }
                }
                _ => keys.push(key),
            }
        }
    }
    walk("", &table, &mut keys);
    keys
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_config_older_than_the_layer_still_changes_the_stamp() {
        let dir = std::env::temp_dir().join(format!("syndr-stamp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (config, layer) = (dir.join("config.toml"), dir.join(SETTINGS_FILE));
        std::fs::write(&layer, "").unwrap();
        let before = super::stamp(&config, &layer);
        std::fs::write(&config, "").unwrap();
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1);
        std::fs::File::options()
            .write(true)
            .open(&config)
            .unwrap()
            .set_modified(old)
            .unwrap();
        let created = super::stamp(&config, &layer);
        assert_ne!(before, created);
        std::fs::remove_file(&config).unwrap();
        assert_eq!(before, super::stamp(&config, &layer));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    use super::*;

    #[test]
    fn layer_values_win_and_tables_merge() {
        let base = "mod_key = \"alt\"\n[backend]\ndisable_direct_scanout = true\n";
        let layer = "[backend]\nexplicit_sync = false\n";
        let merged: Table = ::toml::from_str(&merge(base, layer).unwrap()).unwrap();
        assert_eq!(merged["mod_key"].as_str(), Some("alt"));
        assert_eq!(
            merged["backend"]["disable_direct_scanout"].as_bool(),
            Some(true)
        );
        assert_eq!(merged["backend"]["explicit_sync"].as_bool(), Some(false));
    }

    #[test]
    fn outputs_merge_by_name() {
        let base = "[[outputs]]\nname = \"HDMI-A-1\"\nscale = 2.0\nmode = \"max\"\n\
                    [[outputs]]\nname = \"eDP-1\"\nscale = 1.5\n";
        let layer = "[[outputs]]\nname = \"HDMI-A-1\"\nscale = 1.25\n\
                     [[outputs]]\nname = \"DP-2\"\nvrr = \"on\"\n";
        let merged: Table = ::toml::from_str(&merge(base, layer).unwrap()).unwrap();
        let outs = merged["outputs"].as_array().unwrap();
        assert_eq!(outs.len(), 3);
        assert_eq!(outs[0]["scale"].as_float(), Some(1.25));
        assert_eq!(outs[0]["mode"].as_str(), Some("max"));
        assert_eq!(outs[1]["scale"].as_float(), Some(1.5));
        assert_eq!(outs[2]["vrr"].as_str(), Some("on"));
    }

    #[test]
    fn a_broken_layer_is_left_out_with_a_warning() {
        let dir = std::env::temp_dir().join(format!("syndr-layers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.toml");
        let settings = dir.join(SETTINGS_FILE);
        std::fs::write(&config, "mod_key = \"alt\"\n").unwrap();
        std::fs::write(&settings, "this is = not = toml").unwrap();
        let (text, warning) = read_layered(&config, &settings).unwrap();
        assert_eq!(text, "mod_key = \"alt\"\n");
        assert!(warning.unwrap().contains("ignored"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn keys_parse_outputs_with_dots_in_the_name() {
        assert_eq!(
            SettingKey::parse("outputs.Dell Inc. U2720Q.scale").unwrap(),
            SettingKey::Output {
                name: "Dell Inc. U2720Q".into(),
                field: "scale".into()
            }
        );
        assert_eq!(
            SettingKey::parse("input.trackpad.tap_to_click").unwrap(),
            SettingKey::Path(vec![
                "input".into(),
                "trackpad".into(),
                "tap_to_click".into()
            ])
        );
        assert!(SettingKey::parse("outputs.scale").is_err());
        assert!(SettingKey::parse("a..b").is_err());
    }

    #[test]
    fn apply_settings_lands_all_changes_or_none() {
        let base = "";
        let layer = apply_settings(
            base,
            "",
            vec![
                ("outputs.DP-1.scale".into(), Some(serde_json::json!(1.25))),
                (
                    "outputs.DP-1.mode".into(),
                    Some(serde_json::json!("5120x2160@180")),
                ),
                ("snap.gap".into(), Some(serde_json::json!(8.0))),
            ],
        )
        .unwrap();
        assert_eq!(
            lookup(&layer, &SettingKey::parse("outputs.DP-1.mode").unwrap()),
            Some(Value::String("5120x2160@180".into()))
        );
        assert_eq!(layer_keys(&layer).len(), 3);
        let refused = apply_settings(
            base,
            &layer,
            vec![
                ("snap.gap".into(), None),
                (
                    "outputs.DP-1.vrr".into(),
                    Some(serde_json::json!("sometimes")),
                ),
            ],
        );
        assert!(refused.is_err(), "one bad value refuses the batch");
        let reset = apply_settings(base, &layer, vec![("snap.gap".into(), None)]).unwrap();
        assert_eq!(layer_keys(&reset).len(), 2);
    }

    #[test]
    fn apply_setting_validates_against_the_merged_config() {
        let base = "[snap]\ngap = 8.0\n";
        let layer = apply_setting(base, "", "snap.gap", Some(serde_json::json!(16.0))).unwrap();
        let e = effective(base, &layer, "snap.gap").unwrap();
        assert_eq!(e.value, serde_json::json!(16.0));
        assert_eq!(e.source, Source::Settings);

        assert!(apply_setting(base, "", "snap.nope", Some(serde_json::json!(1))).is_err());
        assert!(apply_setting(base, "", "snap.gap", Some(serde_json::json!("wide"))).is_err());
        assert!(
            apply_setting(
                base,
                "",
                "outputs.HDMI-A-1.vrr",
                Some(serde_json::json!("always"))
            )
            .is_err(),
            "a value the parser only warns about is refused too"
        );
        let layer = apply_setting(
            base,
            "",
            "outputs.HDMI-A-1.scale",
            Some(serde_json::json!(1.25)),
        )
        .unwrap();
        assert_eq!(
            layer_keys(&layer),
            vec!["outputs.HDMI-A-1.scale".to_string()]
        );

        let reset = apply_setting(base, &layer, "outputs.HDMI-A-1.scale", None).unwrap();
        assert_eq!(reset, "");
        assert_eq!(
            effective(base, "", "snap.gap").unwrap().source,
            Source::Config
        );
        let d = effective("", "", "snap.gap").unwrap();
        assert_eq!(
            (d.source, d.value),
            (Source::Default, serde_json::json!(12.0))
        );
    }

    #[test]
    fn set_then_reset_leaves_nothing_behind() {
        let key = SettingKey::parse("outputs.HDMI-A-1.scale").unwrap();
        let layer = edit_layer("", &key, Some(Value::Float(1.25))).unwrap();
        assert!(layer.starts_with("# Written by syndr"));
        assert_eq!(lookup(&layer, &key), Some(Value::Float(1.25)));
        assert_eq!(edit_layer(&layer, &key, None).unwrap(), "");

        let key = SettingKey::parse("input.trackpad.tap_to_click").unwrap();
        let layer = edit_layer("", &key, Some(Value::Boolean(false))).unwrap();
        assert_eq!(lookup(&layer, &key), Some(Value::Boolean(false)));
        assert_eq!(edit_layer(&layer, &key, None).unwrap(), "");
    }
}
