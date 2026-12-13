//! Output scale math: what scale a monitor should get, and which scale
//! actually renders crisply on it.
//!
//! wp-fractional-scale-v1 carries scales in 1/120 steps, so anything finer is
//! lost on the way to clients. Within that grid, a scale that divides the
//! mode exactly gives an integer logical size: every logical pixel edge then
//! lands on a physical one, and fractional-scale clients fill the output with
//! no half-pixel seam. 1.25 on 5120x2160 (4096x1728) is such a scale; 1.3
//! (3938.46 wide) is not.

/// The wp-fractional-scale-v1 denominator.
pub const DENOMINATOR: f64 = 120.0;
/// How far from the requested scale a crisper one may be picked.
const SEARCH: i32 = 6; // ±0.05
pub const MIN_SCALE: f64 = 0.25;
pub const MAX_SCALE: f64 = 10.0;

/// The closest scale to `requested` that clients can be told exactly, nudged
/// (by at most 0.05) to one that divides `mode` into a whole logical size
/// when there is one. `mode` is the physical size after transform; a zero
/// size skips the nudge.
pub fn representable_scale(requested: f64, mode: (i32, i32)) -> f64 {
    let requested = if requested.is_finite() {
        requested.clamp(MIN_SCALE, MAX_SCALE)
    } else {
        1.0
    };
    let base = (requested * DENOMINATOR).round() as i32;
    let (w, h) = mode;
    if w <= 0 || h <= 0 {
        return base as f64 / DENOMINATOR;
    }
    let divides = |k: i32| {
        // w / (k/120) = 120 w / k
        (120 * w) % k == 0 && (120 * h) % k == 0
    };
    (0..=SEARCH)
        .flat_map(|d| [base - d, base + d])
        .filter(|&k| k as f64 >= MIN_SCALE * DENOMINATOR && k as f64 <= MAX_SCALE * DENOMINATOR)
        .find(|&k| divides(k))
        .unwrap_or(base) as f64
        / DENOMINATOR
}

/// Pixel density in pixels per inch along the width, when the EDID gives a
/// physical size.
pub fn ppi(mode: (i32, i32), size_mm: (i32, i32)) -> Option<f64> {
    let (w, _) = mode;
    let (mm_w, mm_h) = size_mm;
    // Projectors and some TVs report 0, or an aspect ratio (16x9 "mm").
    if w <= 0 || mm_w < 100 || mm_h < 50 {
        return None;
    }
    Some(w as f64 / (mm_w as f64 / 25.4))
}

/// A starting scale for a monitor: its density over the density text was
/// designed for at its viewing distance (about 110 PPI for a desk monitor,
/// 135 for a laptop panel held closer), in quarter steps, never below 1.
/// A 40" 5120x2160 ultrawide (~139 PPI) gets 1.25; a 27" 4K (~163) 1.5;
/// a 14" 2880x1800 laptop (~243) 1.75, nudged to 1.8 (1600x1000 logical).
pub fn suggested_scale(mode: (i32, i32), size_mm: (i32, i32), laptop_panel: bool) -> f64 {
    let Some(ppi) = ppi(mode, size_mm) else {
        return 1.0;
    };
    let target = if laptop_panel { 135.0 } else { 110.0 };
    let quarter = ((ppi / target) * 4.0).round() / 4.0;
    representable_scale(quarter.max(1.0), mode)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_scales_stay_put() {
        assert_eq!(representable_scale(1.25, (5120, 2160)), 1.25);
        assert_eq!(representable_scale(1.5, (2560, 1440)), 1.5);
        assert_eq!(representable_scale(2.0, (3840, 2160)), 2.0);
    }

    #[test]
    fn scales_snap_to_the_protocol_grid_and_to_whole_logical_sizes() {
        // 1.3 on 5120x2160 has no whole logical width; 1.25 does and is near.
        let s = representable_scale(1.3, (5120, 2160));
        assert!(
            (5120.0 / s).fract() == 0.0 && (2160.0 / s).fract() == 0.0,
            "{s}"
        );
        assert!((s - 1.3).abs() <= 0.05 + 1e-9);
        // Without a mode, only the 1/120 grid applies.
        assert_eq!(representable_scale(1.333, (0, 0)), 160.0 / 120.0);
        assert!(representable_scale(f64::NAN, (1920, 1080)) == 1.0);
        assert_eq!(representable_scale(50.0, (0, 0)), MAX_SCALE);
    }

    #[test]
    fn every_result_is_on_the_grid() {
        for req in (25..=400).map(|c| c as f64 / 100.0) {
            for mode in [
                (5120, 2160),
                (3840, 2160),
                (2560, 1440),
                (2880, 1800),
                (1366, 768),
            ] {
                let s = representable_scale(req, mode);
                assert!(((s * DENOMINATOR).round() - s * DENOMINATOR).abs() < 1e-9);
                assert!(
                    (s - req).abs() <= 0.05 + 1.0 / DENOMINATOR,
                    "{req} {mode:?} -> {s}"
                );
            }
        }
    }

    #[test]
    fn suggestions_follow_density() {
        // Odyssey G7 G75F: 5120x2160 on a ~934x394 mm panel.
        assert_eq!(suggested_scale((5120, 2160), (934, 394), false), 1.25);
        // 27" 4K.
        assert_eq!(suggested_scale((3840, 2160), (597, 336), false), 1.5);
        // 24" 1080p stays at 1.
        assert_eq!(suggested_scale((1920, 1080), (527, 296), false), 1.0);
        // 14" 2880x1800 laptop.
        assert_eq!(suggested_scale((2880, 1800), (302, 189), true), 1.8);
        // No physical size: 1.
        assert_eq!(suggested_scale((3840, 2160), (0, 0), false), 1.0);
    }
}
