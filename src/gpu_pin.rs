//! Which DRM device the session asked for. On hybrid graphics `xcy gpu mode
//! performance` (and users of other wlroots/aquamarine compositors) pin the
//! display GPU through `WLR_DRM_DEVICES` / `AQ_DRM_DEVICES`; syndr reads its own
//! `SYNDR_DRM_DEVICE` first, then those, so one pin works everywhere.

use std::path::PathBuf;

/// Variables checked, in order. The wlroots ones hold a colon-separated list
/// whose first entry is the device that drives the session.
pub const VARS: [&str; 3] = ["SYNDR_DRM_DEVICE", "WLR_DRM_DEVICES", "AQ_DRM_DEVICES"];

/// The pinned device from `get` (an environment lookup), if any is set.
pub fn pinned(get: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    VARS.iter().find_map(|var| {
        let value = get(var)?;
        let first = value.split(':').map(str::trim).find(|s| !s.is_empty())?;
        Some(PathBuf::from(first))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let pairs: Vec<(String, String)> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |k| pairs.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone())
    }

    #[test]
    fn the_first_entry_of_the_wlroots_list_wins() {
        let e = env(&[("WLR_DRM_DEVICES", "/dev/dri/card1:/dev/dri/card0")]);
        assert_eq!(pinned(e), Some(PathBuf::from("/dev/dri/card1")));
    }

    #[test]
    fn syndrs_own_variable_comes_first() {
        let e = env(&[
            ("SYNDR_DRM_DEVICE", "/dev/dri/card2"),
            ("WLR_DRM_DEVICES", "/dev/dri/card1"),
        ]);
        assert_eq!(pinned(e), Some(PathBuf::from("/dev/dri/card2")));
    }

    #[test]
    fn empty_or_unset_means_no_pin() {
        assert_eq!(pinned(env(&[])), None);
        assert_eq!(pinned(env(&[("WLR_DRM_DEVICES", " : ")])), None);
        let e = env(&[
            ("WLR_DRM_DEVICES", ""),
            ("AQ_DRM_DEVICES", "/dev/dri/card0"),
        ]);
        assert_eq!(pinned(e), Some(PathBuf::from("/dev/dri/card0")));
    }
}
