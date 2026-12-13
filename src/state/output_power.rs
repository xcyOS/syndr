//! Switching monitors off and on without unplugging them.
//!
//! An output that is off leaves the layout exactly as an unplugged one does
//! (its windows move to the survivors) and the backend frees its CRTC, so the
//! other monitors keep their full display bandwidth and VRR range: the reason
//! to park a slow second monitor while a game runs on the fast one. The
//! decision lives here; the udev backend reconciles connectors with
//! [`Syndr::output_enabled`] whenever `pending_enable_check` is set.

use super::Syndr;

/// A connected monitor the backend keeps dark, as clients see it.
#[derive(Clone, Debug, PartialEq)]
pub struct IdleConnector {
    pub name: String,
    pub make: String,
    pub model: String,
    pub serial: String,
    pub physical_size: (i32, i32),
    /// `(width, height, refresh_mhz, preferred)`
    pub modes: Vec<(i32, i32, i32, bool)>,
}

/// What `syndr msg output NAME …` asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerRequest {
    On,
    Off,
    Toggle,
}

impl Syndr {
    /// Whether the connector should be lit: a runtime choice, else
    /// `[[outputs]] enabled`, else on.
    pub fn output_enabled(&self, connector: &str) -> bool {
        self.output_power_overrides
            .get(connector)
            .copied()
            .unwrap_or_else(|| configured_enabled(&self.config, connector))
    }

    /// The VRR mode in force: a runtime choice over `[[outputs]] vrr`.
    pub fn output_vrr(&self, connector: &str) -> syndr::config::VrrMode {
        self.vrr_overrides
            .get(connector)
            .copied()
            .unwrap_or_else(|| {
                self.config
                    .output_config(connector)
                    .map(|c| c.vrr)
                    .unwrap_or_default()
            })
    }

    /// Switch a connected monitor on or off. Returns whether it ends up on.
    /// Refuses to darken the last lit output: the session would have nowhere
    /// to draw and no way back short of a VT switch.
    pub fn request_output_power(
        &mut self,
        connector: &str,
        request: PowerRequest,
    ) -> Result<bool, String> {
        let lit = self.space.outputs().any(|o| o.name() == connector);
        let idle = self.idle_connectors.iter().any(|c| c.name == connector);
        if !lit && !idle {
            return Err(format!("no connected monitor named '{connector}'"));
        }
        let on = match request {
            PowerRequest::On => true,
            PowerRequest::Off => false,
            PowerRequest::Toggle => !lit,
        };
        if !on && lit && !self.space.outputs().any(|o| o.name() != connector) {
            return Err(format!("'{connector}' is the only monitor that is on"));
        }
        self.output_power_overrides.insert(connector.to_owned(), on);
        self.pending_enable_check = true;
        Ok(on)
    }

    /// After a reload: a runtime choice survives unless the configured value
    /// for that output changed, which means the user decided again.
    pub(crate) fn keep_output_choices_across_reload(&mut self, old: &syndr::config::Config) {
        let new = &self.config;
        self.output_power_overrides
            .retain(|name, _| configured_enabled(old, name) == configured_enabled(new, name));
        self.vrr_overrides.retain(|name, _| {
            let vrr = |c: &syndr::config::Config| c.output_config(name).map(|o| o.vrr);
            vrr(old) == vrr(new)
        });
        self.pending_enable_check = true;
    }
}

impl Syndr {
    /// A settings write of `outputs.<entry>.enabled` or `.vrr` is the user
    /// deciding again, even when the value matches the config already (a
    /// settings page lighting a monitor that `output NAME off` parked): drop
    /// the runtime choice of every connector that entry selects.
    pub(crate) fn settings_decided(&mut self, entry: &str, field: &str) {
        let selects = |config: &syndr::config::Config, connector: &str| {
            connector == entry
                || config
                    .output_config(connector)
                    .is_some_and(|c| c.name == entry)
        };
        match field {
            "enabled" => {
                let config = &self.config;
                self.output_power_overrides
                    .retain(|connector, _| !selects(config, connector));
                self.pending_enable_check = true;
            }
            "vrr" => {
                let config = &self.config;
                self.vrr_overrides
                    .retain(|connector, _| !selects(config, connector));
            }
            _ => {}
        }
    }
}

fn configured_enabled(config: &syndr::config::Config, connector: &str) -> bool {
    config.output_config(connector).is_none_or(|c| c.enabled)
}
