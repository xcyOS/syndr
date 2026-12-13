//! What the backend learned about an output's hardware, kept on the output
//! for `syndr msg outputs`. Absent on the nested backend.

use std::cell::{Cell, RefCell};

use smithay::output::Output;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HwMode {
    pub width: i32,
    pub height: i32,
    pub refresh_mhz: i32,
    pub preferred: bool,
}

#[derive(Debug, Default)]
pub struct OutputHardware {
    pub modes: RefCell<Vec<HwMode>>,
    pub scanout_format: RefCell<Option<String>>,
    /// `None` until the connector has been asked (only once VRR is wanted).
    pub vrr_support: Cell<Option<&'static str>>,
    pub vrr_active: Cell<bool>,
    /// The depth (`true` = 10 bit) last tried and not reached, so a reload
    /// doesn't retry a format the hardware refused.
    pub tried_depth: Cell<Option<bool>>,
}

pub fn output_hardware(output: &Output) -> &OutputHardware {
    output.user_data().get_or_insert(OutputHardware::default)
}
