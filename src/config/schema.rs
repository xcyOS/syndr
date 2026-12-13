//! The settings schema: every documented option, read from
//! `config.reference.toml`, for settings apps to draw their pages from. The
//! reference is already the tested source of truth for defaults (see
//! `dev/docs/reference-config-format.md`), so the schema can't drift from the
//! code any more than the docs can.

use serde::{Deserialize, Serialize};

const REFERENCE: &str = include_str!("../../config.reference.toml");

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Setting {
    /// Dotted key, as `syndr msg settings set` takes it.
    pub key: String,
    /// The `[section]` it lives in; "" for top-level keys.
    pub section: String,
    /// The doc heading it falls under ("General", "Outputs", ...).
    pub group: String,
    pub kind: Kind,
    pub default: serde_json::Value,
    /// The reference's description and gloss, joined into plain text.
    pub doc: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Bool,
    Int,
    Float,
    String,
    List,
    Table,
    /// A key, mouse, gesture or touch binding: `"combo" = "action"`.
    Binding,
}

/// A field of an `[[outputs]]` entry (`outputs.<name>.<field>`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OutputField {
    pub field: String,
    pub doc: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Schema {
    pub settings: Vec<Setting>,
    pub output_fields: Vec<OutputField>,
}

pub fn schema() -> Schema {
    parse(REFERENCE)
}

fn is_binding_section(section: &str) -> bool {
    let root = section.split('.').next().unwrap_or("");
    matches!(root, "keybindings" | "mouse" | "gestures" | "touch")
}

/// The `key = value` part of a default line and its inline gloss. The gloss
/// starts at the first `#` that leaves a prefix TOML accepts, so a `#` inside a
/// quoted value (a colour) stays in the value.
fn split_decl(decl: &str) -> Option<(String, toml::Value, String)> {
    let mut candidates: Vec<usize> = decl.match_indices('#').map(|(i, _)| i).collect();
    candidates.push(decl.len());
    for cut in candidates {
        let (head, tail) = decl.split_at(cut);
        if let Ok(table) = toml::from_str::<toml::Table>(head)
            && table.len() == 1
            && let Some((key, value)) = table.into_iter().next()
        {
            let gloss = tail.trim_start_matches('#').trim().to_string();
            return Some((key, value, gloss));
        }
    }
    None
}

fn kind_of(value: &toml::Value) -> Kind {
    match value {
        toml::Value::Boolean(_) => Kind::Bool,
        toml::Value::Integer(_) => Kind::Int,
        toml::Value::Float(_) => Kind::Float,
        toml::Value::Array(_) => Kind::List,
        toml::Value::Table(_) => Kind::Table,
        _ => Kind::String,
    }
}

fn to_json(value: toml::Value) -> serde_json::Value {
    serde_json::to_value(value).unwrap_or(serde_json::Value::Null)
}

fn parse(reference: &str) -> Schema {
    let mut settings = Vec::new();
    let mut output_fields: Vec<OutputField> = Vec::new();
    let mut section = String::new();
    let mut group = String::new();
    // Prose since the last blank line or default: the description of the
    // defaults that follow it.
    let mut prose: Vec<String> = Vec::new();
    let mut in_example = false;
    let mut in_output_fields = false;
    let mut last: Option<usize> = None;
    // A commented-out subtable header (`# [navigation.bookmarks]`) documents
    // a table that is empty by default; its keys follow until the blank line.
    let mut sub_section: Option<String> = None;

    for line in reference.lines() {
        if line.trim().is_empty() {
            sub_section = None;
            prose.clear();
            in_example = false;
            in_output_fields = false;
            last = None;
            continue;
        }
        if let Some(header) = line.strip_prefix('[') {
            section = header
                .trim_start_matches('[')
                .trim_end_matches(']')
                .to_string();
            sub_section = None;
            prose.clear();
            last = None;
            continue;
        }
        if let Some(heading) = line
            .strip_prefix("# ### ")
            .or_else(|| line.strip_prefix("# ## "))
        {
            group = heading.trim().to_string();
            continue;
        }
        if let Some(text) = line.strip_prefix("# #") {
            let text = text.strip_prefix(' ').unwrap_or(text);
            last = None;
            if text.trim().is_empty() {
                in_output_fields = false;
            }
            if text.starts_with("Example:") {
                in_example = true;
                continue;
            }
            if text.starts_with("Supported fields:") {
                in_output_fields = group == "Outputs";
                continue;
            }
            if in_output_fields {
                // `  field  — description`, continuations indented further.
                if let Some((field, doc)) = text.trim_start().split_once('—')
                    && text.starts_with("  ")
                    && !text.starts_with("    ")
                {
                    output_fields.push(OutputField {
                        field: field.trim().to_string(),
                        doc: doc.trim().to_string(),
                    });
                } else if let Some(f) = output_fields.last_mut() {
                    f.doc.push(' ');
                    f.doc.push_str(text.trim());
                }
                continue;
            }
            if !in_example {
                prose.push(text.to_string());
            }
            continue;
        }
        if let Some(decl) = line.strip_prefix("# ") {
            if in_example {
                continue;
            }
            if let Some(header) = decl.strip_prefix('[') {
                sub_section = Some(header.trim_end_matches(']').to_string());
                continue;
            }
            let section = sub_section.as_ref().unwrap_or(&section);
            let Some((key, value, gloss)) = split_decl(decl) else {
                continue;
            };
            let binding = is_binding_section(section);
            let full_key = if section.is_empty() {
                key
            } else {
                format!("{section}.{key}")
            };
            let mut doc = prose.join(" ").trim().to_string();
            if !gloss.is_empty() {
                if !doc.is_empty() {
                    doc.push(' ');
                }
                doc.push_str(&gloss);
            }
            settings.push(Setting {
                key: full_key,
                section: section.clone(),
                group: group.clone(),
                kind: if binding {
                    Kind::Binding
                } else {
                    kind_of(&value)
                },
                default: to_json(value),
                doc,
            });
            last = Some(settings.len() - 1);
            continue;
        }
        // A gloss continuation: leading spaces, then `#`.
        if let Some(i) = last
            && let Some(text) = line.trim_start().strip_prefix('#')
        {
            settings[i].doc.push(' ');
            settings[i].doc.push_str(text.trim());
        }
    }
    Schema {
        settings,
        output_fields,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find<'a>(s: &'a Schema, key: &str) -> &'a Setting {
        s.settings
            .iter()
            .find(|x| x.key == key)
            .unwrap_or_else(|| panic!("{key} missing from the schema"))
    }

    #[test]
    fn the_reference_yields_typed_settings() {
        let s = schema();
        let mod_key = find(&s, "mod_key");
        assert_eq!(mod_key.kind, Kind::String);
        assert_eq!(mod_key.default, serde_json::json!("super"));
        assert_eq!(mod_key.group, "General");
        assert!(mod_key.doc.contains("Window manager modifier"));

        let sync = find(&s, "backend.explicit_sync");
        assert_eq!(sync.kind, Kind::Bool);
        assert_eq!(sync.default, serde_json::json!(true));
        assert!(sync.doc.contains("linux-drm-syncobj-v1"));
        assert!(
            sync.doc.contains("NVIDIA"),
            "continuation lines join: {}",
            sync.doc
        );

        assert_eq!(find(&s, "cursor.size").kind, Kind::Int);
        assert_eq!(
            find(&s, "output.outline.color").default,
            serde_json::json!("#ffffff")
        );
        assert_eq!(find(&s, "bindings.disable_defaults").kind, Kind::List);
        assert_eq!(
            find(&s, "navigation.bookmarks.1").default,
            serde_json::json!([-1750, 1750])
        );
    }

    #[test]
    fn bindings_are_marked_and_examples_are_skipped() {
        let s = schema();
        assert_eq!(find(&s, "mouse.on-window.alt+left").kind, Kind::Binding);
        assert!(
            s.settings.iter().all(|x| x.key != "outputs.name"),
            "example bodies are not settings"
        );
    }

    #[test]
    fn output_fields_come_from_the_supported_fields_block() {
        let s = schema();
        let names: Vec<&str> = s.output_fields.iter().map(|f| f.field.as_str()).collect();
        for want in ["name", "scale", "mode", "vrr", "bit_depth", "outer_gap"] {
            assert!(names.contains(&want), "{want} missing: {names:?}");
        }
        let vrr = s.output_fields.iter().find(|f| f.field == "vrr").unwrap();
        assert!(vrr.doc.contains("fullscreen"));
    }

    #[test]
    fn every_schema_key_is_unique() {
        let s = schema();
        let mut seen = std::collections::HashSet::new();
        for x in &s.settings {
            assert!(seen.insert(&x.key), "duplicate {}", x.key);
        }
    }
}
