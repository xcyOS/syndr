//! `syndr msg settings` and `syndr msg outputs`: the surface settings apps
//! (yarro) drive syndr through. Writes go to the settings layer
//! (`config::layers`), never to the hand-written config.

use smithay::output::Output;
use smithay::utils::Transform;

use super::protocol::{ModeDetail, OutputDetail, Reply, Response, SettingsRequest};
use crate::state::Syndr;
use syndr::config::layers;

fn read_or_empty(path: &std::path::Path) -> Result<String, String> {
    match std::fs::read_to_string(path) {
        Ok(s) => Ok(s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("failed to read {}: {e}", path.display())),
    }
}

/// Replace the layer file in one rename, so a reload (ours or the inotify
/// watch's) never reads half of it. An empty layer removes the file.
fn write_layer(path: &std::path::Path, text: &str) -> Result<(), String> {
    if text.is_empty() {
        return match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("failed to remove {}: {e}", path.display())),
        };
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("failed to create {}: {e}", dir.display()))?;
    }
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("failed to write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("failed to replace {}: {e}", path.display()))
}

/// Reload now, and record the files' mtime as seen so the inotify watch
/// doesn't reload the same change a second time.
fn reload_after_write(
    state: &mut Syndr,
    config_path: &std::path::Path,
    layer_path: &std::path::Path,
) {
    state.config_file_mtime = [config_path, layer_path]
        .into_iter()
        .filter_map(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
        .max();
    state.reload_config();
}

pub(super) fn cmd_settings(request: SettingsRequest, state: &mut Syndr) -> Reply {
    let (config_path, layer_path) = state.config_files();
    match request {
        SettingsRequest::Schema => Ok(Response::SettingsSchema(Box::new(
            syndr::config::schema::schema(),
        ))),
        SettingsRequest::Get { key } => {
            let base = read_or_empty(&config_path)?;
            let layer = read_or_empty(&layer_path)?;
            match key {
                Some(key) => layers::effective(&base, &layer, &key).map(Response::Setting),
                None => layers::layer_keys(&layer)
                    .iter()
                    .map(|k| layers::effective(&base, &layer, k))
                    .collect::<Result<Vec<_>, _>>()
                    .map(Response::Settings),
            }
        }
        SettingsRequest::Set { key, value } => {
            apply(state, &config_path, &layer_path, &key, Some(value))
        }
        SettingsRequest::Reset { key } => apply(state, &config_path, &layer_path, &key, None),
        SettingsRequest::Apply { changes } => {
            let base = read_or_empty(&config_path)?;
            let layer = read_or_empty(&layer_path)?;
            let keys: Vec<String> = changes.iter().map(|c| c.key.clone()).collect();
            let new_layer = layers::apply_settings(
                &base,
                &layer,
                changes.into_iter().map(|c| (c.key, c.value)).collect(),
            )?;
            if new_layer != layer {
                write_layer(&layer_path, &new_layer)?;
                reload_after_write(state, &config_path, &layer_path);
            }
            keys.iter()
                .map(|k| layers::effective(&base, &new_layer, k))
                .collect::<Result<Vec<_>, _>>()
                .map(Response::Settings)
        }
    }
}

fn apply(
    state: &mut Syndr,
    config_path: &std::path::Path,
    layer_path: &std::path::Path,
    key: &str,
    value: Option<serde_json::Value>,
) -> Reply {
    let base = read_or_empty(config_path)?;
    let layer = read_or_empty(layer_path)?;
    let new_layer = layers::apply_setting(&base, &layer, key, value)?;
    if new_layer != layer {
        write_layer(layer_path, &new_layer)?;
        reload_after_write(state, config_path, layer_path);
    }
    layers::effective(&base, &new_layer, key).map(Response::Setting)
}

fn transform_name(t: Transform) -> &'static str {
    match t {
        Transform::Normal => "normal",
        Transform::_90 => "90",
        Transform::_180 => "180",
        Transform::_270 => "270",
        Transform::Flipped => "flipped",
        Transform::Flipped90 => "flipped-90",
        Transform::Flipped180 => "flipped-180",
        Transform::Flipped270 => "flipped-270",
    }
}

fn is_laptop_panel(connector: &str) -> bool {
    ["eDP", "LVDS", "DSI"]
        .iter()
        .any(|p| connector.starts_with(p))
}

fn output_detail(state: &Syndr, output: &Output) -> OutputDetail {
    let name = output.name();
    let props = output.physical_properties();
    let current = output.current_mode();
    let mode_px = current.map(|m| (m.size.w, m.size.h)).unwrap_or((0, 0));
    let size_mm = (props.size.w, props.size.h);
    let hw = crate::state::output_hw::output_hardware(output);
    let mut modes: Vec<ModeDetail> = hw
        .modes
        .borrow()
        .iter()
        .map(|m| ModeDetail {
            width: m.width,
            height: m.height,
            refresh_mhz: m.refresh_mhz,
            preferred: m.preferred,
            current: current.is_some_and(|c| {
                (c.size.w, c.size.h) == (m.width, m.height)
                    && (c.refresh - m.refresh_mhz).abs() <= 500
            }),
        })
        .collect();
    if modes.is_empty()
        && let Some(c) = current
    {
        modes.push(ModeDetail {
            width: c.size.w,
            height: c.size.h,
            refresh_mhz: c.refresh,
            preferred: true,
            current: true,
        });
    }
    let logical = crate::state::output_logical_size(output);
    let location = state
        .space
        .output_geometry(output)
        .map(|g| [g.loc.x, g.loc.y])
        .unwrap_or([0, 0]);
    let cfg = state.config.output_config(&name);
    let make_model = format!("{} {}", props.make, props.model);
    let mut identities = Vec::new();
    if !props.serial_number.is_empty() {
        identities.push(format!("{make_model} {}", props.serial_number));
    }
    identities.push(make_model);
    identities.push(props.model.clone());
    OutputDetail {
        config_entry: cfg.map(|c| c.name.clone()).filter(|n| n != "*"),
        identities,
        make: props.make,
        model: props.model,
        serial: props.serial_number,
        size_mm: [size_mm.0, size_mm.1],
        ppi: syndr::scale::ppi(mode_px, size_mm),
        modes,
        scale: output.current_scale().fractional_scale(),
        suggested_scale: syndr::scale::suggested_scale(mode_px, size_mm, is_laptop_panel(&name)),
        logical_size: [logical.w, logical.h],
        position: location,
        transform: transform_name(output.current_transform()).into(),
        vrr_support: hw.vrr_support.get().map(str::to_owned),
        vrr_mode: match cfg.map(|c| c.vrr).unwrap_or_default() {
            syndr::config::VrrMode::Off => "off",
            syndr::config::VrrMode::On => "on",
            syndr::config::VrrMode::Fullscreen => "fullscreen",
        }
        .into(),
        vrr_active: hw.vrr_active.get(),
        bit_depth: match cfg.map(|c| c.bit_depth).unwrap_or_default() {
            syndr::config::BitDepth::Eight => 8,
            syndr::config::BitDepth::Ten => 10,
        },
        scanout_format: hw.scanout_format.borrow().clone(),
        name,
    }
}

pub(super) fn cmd_outputs(state: &Syndr) -> Reply {
    let mut outputs: Vec<OutputDetail> = state
        .space
        .outputs()
        .map(|o| output_detail(state, o))
        .collect();
    outputs.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Response::Outputs(outputs))
}
