use smithay::output::Output;

use super::Syndr;

/// Minutes after local midnight, from the C library's idea of the local zone.
fn local_minute() -> u32 {
    // SAFETY: time(NULL) and localtime_r with a zeroed out-parameter that
    // lives on this stack frame; localtime_r is the thread-safe variant.
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            return 0;
        }
        (tm.tm_hour * 60 + tm.tm_min).clamp(0, 24 * 60 - 1) as u32
    }
}

impl Syndr {
    /// Put the night-light temperature due now into every output's gamma
    /// LUT, touching only outputs whose state changed. Runs once a minute,
    /// after a config reload and when an output connects.
    pub fn apply_night_light(&mut self) {
        let want = self.config.night_light.wanted(local_minute());
        let outputs: Vec<Output> = self.space.outputs().cloned().collect();
        self.night_light_shown
            .retain(|name, _| outputs.iter().any(|o| &o.name() == name));
        for output in outputs {
            let name = output.name();
            if self.gamma_control_manager_state.holds(&output) {
                // the client's LUT stands; ours is re-applied once it lets go
                self.night_light_shown.remove(&name);
                continue;
            }
            let shown = self.night_light_shown.get(&name).copied();
            // never reset a LUT syndr did not set: nothing to undo
            if shown == Some(want) || (shown.is_none() && want.is_none()) {
                continue;
            }
            let Some(dev) = self.udev_device.as_ref() else {
                return;
            };
            let ramp = match want {
                Some(k) => match dev.get_gamma_size(&output) {
                    Some(size) => Some(syndr::night_light::ramp(size as usize, k)),
                    None => continue,
                },
                None => None,
            };
            if dev.set_gamma(&output, ramp).is_some() {
                self.night_light_shown.insert(name, want);
            } else {
                tracing::warn!("night light: gamma not set on {name}");
            }
        }
    }

    /// Whether the minute tick has anything to do: the night light is on, or
    /// a correction it set is still shown and must be lifted.
    pub fn night_light_tick_needed(&self) -> bool {
        self.config.night_light.enabled || self.night_light_shown.values().any(Option::is_some)
    }

    /// Register the minute tick unless it already runs. It drops itself once
    /// [`Self::night_light_tick_needed`] is false, so a session with the night
    /// light off has no minute wakeup; a reload that turns it on arms it again.
    pub fn arm_night_light_timer(&mut self, first: std::time::Duration) {
        use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
        if self.night_light_timer_armed {
            return;
        }
        let inserted = self.loop_handle.insert_source(
            Timer::from_duration(first),
            |_, _, data: &mut Syndr| {
                data.apply_night_light();
                if data.night_light_tick_needed() {
                    TimeoutAction::ToDuration(std::time::Duration::from_secs(60))
                } else {
                    data.night_light_timer_armed = false;
                    TimeoutAction::Drop
                }
            },
        );
        match inserted {
            Ok(_) => self.night_light_timer_armed = true,
            Err(e) => tracing::warn!("night light timer: {e}"),
        }
    }
}
