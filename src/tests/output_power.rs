//! Switching a monitor off and back on without unplugging it: the policy in
//! `state/output_power.rs`, its IPC, its wlr-output-management side and how a
//! runtime choice lives through a config reload. The CRTC work itself is the
//! udev backend's and needs real DRM (`dev/rig`).

use std::path::PathBuf;

use syndr::config::VrrMode;
use syndr::protocols::output_management::{OutputManagementHandler, RequestedHeadConfig};

use super::Fixture;
use crate::ipc::dispatch;
use crate::ipc::protocol::{OutputPower, Request, Response};
use crate::state::output_power::{IdleConnector, PowerRequest};

fn idle(name: &str) -> IdleConnector {
    IdleConnector {
        name: name.into(),
        make: "AOC".into(),
        model: "Q3279VWF".into(),
        serial: String::new(),
        physical_size: (698, 393),
        modes: vec![(2560, 1440, 74_968, true), (1920, 1080, 60_000, false)],
    }
}

fn head(name: &str, enabled: bool) -> RequestedHeadConfig {
    RequestedHeadConfig {
        output_name: name.into(),
        enabled,
        mode_index: None,
        custom_mode: None,
        position: None,
        transform: None,
        scale: None,
        adaptive_sync: None,
    }
}

#[test]
fn an_unknown_connector_is_refused() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let err = f
        .state()
        .request_output_power("DP-9", PowerRequest::Off)
        .unwrap_err();
    assert!(err.contains("DP-9"), "{err}");
    assert!(f.state().output_power_overrides.is_empty());
}

#[test]
fn the_last_lit_monitor_never_goes_dark() {
    let mut f = Fixture::new();
    let out = f.add_output(1, (1920, 1080));
    let name = out.name();
    for request in [PowerRequest::Off, PowerRequest::Toggle] {
        assert!(f.state().request_output_power(&name, request).is_err());
    }
    assert!(f.state().output_enabled(&name));
}

#[test]
fn a_second_monitor_switches_off_and_an_idle_one_back_on() {
    let mut f = Fixture::new();
    let a = f.add_output(1, (1920, 1080)).name();
    let b = f.add_output(2, (2560, 1440)).name();
    f.state().pending_enable_check = false;

    assert_eq!(
        f.state().request_output_power(&b, PowerRequest::Toggle),
        Ok(false)
    );
    assert!(!f.state().output_enabled(&b));
    assert!(f.state().output_enabled(&a));
    assert!(
        f.state().pending_enable_check,
        "the backend is asked to act"
    );

    // The backend dropped it from the layout and keeps it as an idle connector.
    f.state().idle_connectors.push(idle("DP-2"));
    assert_eq!(
        f.state().request_output_power("DP-2", PowerRequest::Toggle),
        Ok(true)
    );
    assert!(f.state().output_enabled("DP-2"));
}

#[test]
fn the_ipc_command_reaches_the_policy() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let b = f.add_output(2, (2560, 1440)).name();
    let reply = dispatch(
        Request::OutputPower {
            name: b.clone(),
            power: OutputPower::Off,
        },
        f.state(),
    );
    assert!(matches!(reply, Ok(Response::Ok)), "{reply:?}");
    assert!(!f.state().output_enabled(&b));
    let reply = dispatch(
        Request::OutputPower {
            name: "nope".into(),
            power: OutputPower::On,
        },
        f.state(),
    );
    assert!(reply.is_err());
}

#[test]
fn outputs_lists_an_idle_monitor_as_off_with_its_modes() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    f.state().idle_connectors.push(idle("DP-2"));
    let Ok(Response::Outputs(list)) = dispatch(Request::Outputs, f.state()) else {
        panic!("no outputs reply")
    };
    assert!(list.iter().find(|o| o.name != "DP-2").unwrap().enabled);
    let parked = list.iter().find(|o| o.name == "DP-2").expect("idle listed");
    assert!(!parked.enabled);
    assert_eq!(parked.model, "Q3279VWF");
    assert_eq!(parked.modes.len(), 2);
    assert!(parked.modes.iter().all(|m| !m.current));
}

#[test]
fn an_old_reply_without_enabled_reads_as_on() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let Ok(Response::Outputs(list)) = dispatch(Request::Outputs, f.state()) else {
        panic!("no outputs reply")
    };
    let mut json = serde_json::to_value(&list[0]).unwrap();
    json.as_object_mut().unwrap().remove("enabled");
    let detail: crate::ipc::protocol::OutputDetail = serde_json::from_value(json).unwrap();
    assert!(detail.enabled);
}

struct ConfigFile {
    dir: PathBuf,
    path: PathBuf,
}

impl ConfigFile {
    fn new(tag: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("syndr-output-power-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        ConfigFile { dir, path }
    }

    fn load(&self, f: &mut Fixture, toml: &str) {
        std::fs::write(&self.path, toml).unwrap();
        f.state().config_files_override = Some((self.path.clone(), self.dir.join("settings.toml")));
        f.state().reload_config();
        // Only the udev backend drains these; an `[[outputs]]` entry queues one.
        f.state().pending_mode_changes.clear();
    }
}

impl Drop for ConfigFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn a_runtime_choice_survives_a_reload_until_the_config_decides_again() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let b = f.add_output(2, (2560, 1440)).name();
    let file = ConfigFile::new("reload");
    let entry = |enabled: bool| format!("[[outputs]]\nname = \"{b}\"\nenabled = {enabled}\n");
    file.load(&mut f, &entry(true));

    f.state()
        .request_output_power(&b, PowerRequest::Off)
        .unwrap();
    file.load(&mut f, &format!("{}[snap]\ngap = 9.0\n", entry(true)));
    assert!(
        !f.state().output_enabled(&b),
        "an unrelated edit keeps it off"
    );

    f.state()
        .request_output_power(&b, PowerRequest::On)
        .unwrap();
    file.load(&mut f, &entry(false));
    assert!(
        f.state().output_power_overrides.is_empty(),
        "the config decided again"
    );
    assert!(!f.state().output_enabled(&b), "enabled = false parks it");

    f.state()
        .request_output_power(&b, PowerRequest::On)
        .unwrap();
    file.load(&mut f, &entry(true));
    assert!(f.state().output_power_overrides.is_empty());
    assert!(f.state().output_enabled(&b));
}

#[test]
fn wlr_apply_never_disables_every_head() {
    let mut f = Fixture::new();
    let a = f.add_output(1, (1920, 1080)).name();
    let b = f.add_output(2, (2560, 1440)).name();
    assert!(
        !f.state()
            .apply_output_config(vec![head(&a, false), head(&b, false)])
    );
    assert!(f.state().output_enabled(&a) && f.state().output_enabled(&b));
}

#[test]
fn wlr_adaptive_sync_overrides_vrr_only_when_it_changes_something() {
    let mut f = Fixture::new();
    let a = f.add_output(1, (1920, 1080)).name();
    let file = ConfigFile::new("vrr");
    file.load(
        &mut f,
        &format!("[[outputs]]\nname = \"{a}\"\nvrr = \"fullscreen\"\n"),
    );

    // An echo of the reported state (VRR not active) keeps `fullscreen`.
    let mut echo = head(&a, true);
    echo.adaptive_sync = Some(false);
    assert!(f.state().apply_output_config(vec![echo]));
    assert_eq!(f.state().output_vrr(&a), VrrMode::Fullscreen);

    let mut on = head(&a, true);
    on.adaptive_sync = Some(true);
    assert!(f.state().apply_output_config(vec![on]));
    assert_eq!(f.state().output_vrr(&a), VrrMode::On);
}

#[test]
fn a_settings_page_lights_a_parked_monitor_even_when_the_config_already_says_on() {
    let mut f = Fixture::new();
    f.add_output(1, (1920, 1080));
    let b = f.add_output(2, (2560, 1440)).name();
    let file = ConfigFile::new("settings");
    file.load(&mut f, "");
    f.state()
        .request_output_power(&b, PowerRequest::Off)
        .unwrap();

    let reply = dispatch(
        Request::Settings(crate::ipc::protocol::SettingsRequest::Set {
            key: format!("outputs.{b}.enabled"),
            value: serde_json::json!(true),
        }),
        f.state(),
    );
    f.state().pending_mode_changes.clear();
    assert!(reply.is_ok(), "{reply:?}");
    assert!(f.state().output_enabled(&b));
    assert!(f.state().output_power_overrides.is_empty());
}
