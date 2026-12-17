//! Night light: a warmer screen between two times of day, through the CRTC
//! gamma LUT syndr already drives for wlr-gamma-control. Built in, so no
//! wlsunset/gammastep process runs beside the compositor; a gamma-control
//! client, while it holds an output, still wins there.

/// `[night_light]`: off by default.
#[derive(Clone, Debug, PartialEq)]
pub struct NightLight {
    pub enabled: bool,
    /// Colour temperature at night, in kelvin (1000–6500).
    pub temperature: u32,
    /// Minutes after local midnight when the night starts and ends.
    pub start: u32,
    pub end: u32,
}

impl Default for NightLight {
    fn default() -> Self {
        Self {
            enabled: false,
            temperature: 4000,
            start: 20 * 60,
            end: 7 * 60,
        }
    }
}

impl NightLight {
    /// The temperature to show at `minute` of the local day, or `None` for
    /// no correction.
    pub fn wanted(&self, minute: u32) -> Option<u32> {
        (self.enabled && self.temperature < 6500 && is_night(minute, self.start, self.end))
            .then_some(self.temperature)
    }
}

/// "HH:MM" as minutes after midnight.
pub fn parse_hhmm(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Is `minute` inside [start, end), the span wrapping past midnight when
/// it ends before it starts? start = end is the whole day (night light "on").
pub fn is_night(minute: u32, start: u32, end: u32) -> bool {
    match start.cmp(&end) {
        std::cmp::Ordering::Less => (start..end).contains(&minute),
        std::cmp::Ordering::Greater => minute >= start || minute < end,
        std::cmp::Ordering::Equal => true,
    }
}

/// The white point of `kelvin` as red, green and blue factors in 0..=1
/// (Tanner Helland's blackbody fit, the curve wlsunset and redshift use in
/// spirit), normalised so 6500 K is neutral.
pub fn white_point(kelvin: u32) -> [f64; 3] {
    let t = f64::from(kelvin.clamp(1000, 6500)) / 100.0;
    let r = if t <= 66.0 {
        255.0
    } else {
        329.698_727_446 * (t - 60.0).powf(-0.133_204_759_2)
    };
    let g = if t <= 66.0 {
        99.470_802_586_1 * t.ln() - 161.119_568_166_1
    } else {
        288.122_169_528_3 * (t - 60.0).powf(-0.075_514_849_2)
    };
    let b = if t >= 66.0 {
        255.0
    } else if t <= 19.0 {
        0.0
    } else {
        138.517_731_223_1 * (t - 10.0).ln() - 305.044_792_730_7
    };
    let neutral = [255.0, 254.0, 250.0_f64];
    let f = |v: f64, n: f64| (v.clamp(0.0, 255.0) / n).clamp(0.0, 1.0);
    [f(r, neutral[0]), f(g, neutral[1]), f(b, neutral[2])]
}

/// A gamma LUT of `size` entries per channel, laid out red, green, blue
/// (the wlr-gamma-control layout syndr's gamma path takes).
pub fn ramp(size: usize, kelvin: u32) -> Vec<u16> {
    let wp = white_point(kelvin);
    let mut out = Vec::with_capacity(size * 3);
    for k in wp {
        for i in 0..size {
            let v = if size > 1 {
                i as f64 / (size - 1) as f64
            } else {
                1.0
            };
            out.push((v * k * f64::from(u16::MAX)).round() as u16);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_night_wraps_past_midnight() {
        let (s, e) = (20 * 60, 7 * 60);
        assert!(is_night(23 * 60, s, e));
        assert!(is_night(3 * 60, s, e));
        assert!(!is_night(12 * 60, s, e));
        assert!(is_night(s, s, e) && !is_night(e, s, e));
        assert!(is_night(13 * 60, 12 * 60, 14 * 60), "a daytime span");
        assert!(
            is_night(0, 0, 0) && is_night(900, 600, 600),
            "start = end: always"
        );
    }

    #[test]
    fn times_parse_strictly() {
        assert_eq!(parse_hhmm("20:30"), Some(20 * 60 + 30));
        assert_eq!(parse_hhmm(" 7:05 "), Some(7 * 60 + 5));
        assert_eq!(parse_hhmm("24:00"), None);
        assert_eq!(parse_hhmm("7"), None);
    }

    #[test]
    fn warmer_means_less_blue_and_6500_is_neutral() {
        let n = white_point(6500);
        assert!(n.iter().all(|c| (c - 1.0).abs() < 0.02), "{n:?}");
        let w = white_point(3000);
        assert!(w[0] > 0.99 && w[2] < w[1] && w[1] < w[0], "{w:?}");
    }

    #[test]
    fn the_ramp_has_three_channels_and_rises() {
        let r = ramp(256, 4000);
        assert_eq!(r.len(), 768);
        assert_eq!(r[0], 0);
        assert!(r[255] > r[511 + 1 - 1] || r[255] >= r[511]);
        assert!(r[1..256].windows(2).all(|w| w[0] <= w[1]));
        assert!(r[767] < r[255], "blue tops out below red");
    }

    #[test]
    fn off_or_day_is_no_correction() {
        let n = NightLight {
            enabled: true,
            ..Default::default()
        };
        assert_eq!(n.wanted(22 * 60), Some(4000));
        assert_eq!(n.wanted(12 * 60), None);
        assert_eq!(NightLight::default().wanted(22 * 60), None);
        let neutral = NightLight {
            enabled: true,
            temperature: 6500,
            ..Default::default()
        };
        assert_eq!(neutral.wanted(22 * 60), None);
    }
}
