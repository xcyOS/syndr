use std::collections::HashMap;
use std::time::{Duration, Instant};

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::memory::MemoryRenderBuffer;
use smithay::input::pointer::CursorImageStatus;
use smithay::utils::{Logical, Point, Transform};

use super::Syndr;

/// Embedded left-pointer fallback used when no xcursor theme is resolvable
/// (e.g. minimal NixOS configs). 24×24 RGBA, hotspot (7, 4). Sourced from
/// the elementary cursor theme (GPL-3.0); see resources/fallback_cursor.LICENSE.md.
static FALLBACK_CURSOR_RGBA: &[u8] = include_bytes!("../../resources/fallback_cursor.rgba");
const FALLBACK_CURSOR_SIZE: i32 = 24;
const FALLBACK_CURSOR_HOTSPOT: (i32, i32) = (7, 4);

/// All animation frames for a loaded xcursor, at a single nominal size.
pub struct CursorFrames {
    /// (buffer, hotspot, delay_ms) per frame.
    pub frames: Vec<(MemoryRenderBuffer, Point<i32, Logical>, u32)>,
    /// Sum of all frame delays. 0 = static cursor (single frame or all delays zero).
    pub total_duration_ms: u32,
}

impl CursorFrames {
    /// The frame shown `elapsed` into the session and the milliseconds left
    /// before the next one; `None` for a static cursor.
    pub fn frame_at(&self, elapsed: Duration) -> Option<(usize, u32)> {
        if self.total_duration_ms == 0 {
            return None;
        }
        // Wrap within one cycle first, in u128, so a session that has run for
        // more than 49.7 days does not jump the animation when u32 overflows.
        let into = (elapsed.as_millis() % u128::from(self.total_duration_ms)) as u32;
        let mut acc = 0u32;
        for (i, &(_, _, delay)) in self.frames.iter().enumerate() {
            acc += delay;
            if into < acc {
                return Some((i, acc - into));
            }
        }
        Some((0, 1))
    }
}

/// Cursor-related state: current image, grab ownership, animation cache.
pub struct CursorState {
    pub cursor_status: CursorImageStatus,
    /// True while a compositor grab (pan/resize) owns the cursor icon.
    pub grab_cursor: bool,
    /// True while the pointer is over an SSD decoration area.
    pub decoration_cursor: bool,
    /// Hidden because touch input is in use. Kept separate from `cursor_status`
    /// (which is client-owned) so the app's requested shape survives until the
    /// next real pointer motion restores it.
    pub hidden_by_touch: bool,
    pub cursor_buffers: HashMap<String, CursorFrames>,
    /// Loading cursor show time.
    pub exec_cursor_show_at: Option<Instant>,
    /// Loading cursor deadline.
    pub exec_cursor_deadline: Option<Instant>,
    /// The animated cursor frame last composed (cursor name, frame index):
    /// an animated cursor redraws when its frame changes, not on every vblank.
    pub anim_shown: Option<(String, usize)>,
    /// A timer is armed for the next cursor frame or loading-cursor step.
    pub wake_armed: bool,
}

impl CursorState {
    pub fn new() -> Self {
        Self {
            cursor_status: CursorImageStatus::default_named(),
            grab_cursor: false,
            decoration_cursor: false,
            hidden_by_touch: false,
            cursor_buffers: HashMap::new(),
            exec_cursor_show_at: None,
            exec_cursor_deadline: None,
            anim_shown: None,
            wake_armed: false,
        }
    }

    /// The frame of the current animated cursor `elapsed` into the session,
    /// and how long that frame stays up.
    pub fn animated_frame(&self, elapsed: Duration) -> Option<(&str, usize, Duration)> {
        let CursorImageStatus::Named(icon) = &self.cursor_status else {
            return None;
        };
        let name = icon.name();
        let frames = self.cursor_buffers.get(name)?;
        let (idx, left_ms) = frames.frame_at(elapsed)?;
        Some((name, idx, Duration::from_millis(u64::from(left_ms.max(1)))))
    }

    /// Load all xcursor animation frames by name and cache them.
    /// Returns a reference to the cached `CursorFrames`.
    ///
    /// If theme resolution fails for `name == "default"`, the embedded fallback
    /// shape is used so the pointer stays visible on systems with no usable
    /// cursor theme (e.g. minimal NixOS configs).
    pub fn load_xcursor(
        &mut self,
        name: &str,
        theme_name: &str,
        target_size: u32,
    ) -> Option<&CursorFrames> {
        if !self.cursor_buffers.contains_key(name) {
            let from_theme = load_from_theme(name, theme_name, target_size);
            let frames = match from_theme {
                Some(f) => f,
                None if name == "default" => fallback_frames(),
                None => return None,
            };
            self.cursor_buffers.insert(name.to_string(), frames);
        }
        self.cursor_buffers.get(name)
    }
}

impl Syndr {
    /// The cursor needs a frame now: its animation moved to a frame not yet
    /// composed, or the loading cursor reached its show time or deadline.
    pub fn cursor_redraw_due(&self) -> bool {
        let now = Instant::now();
        if self.cursor.exec_cursor_show_at.is_some_and(|t| now >= t)
            || self.cursor.exec_cursor_deadline.is_some_and(|t| now >= t)
        {
            return true;
        }
        self.cursor
            .animated_frame(self.start_time.elapsed())
            .is_some_and(|(name, idx, _)| {
                self.cursor
                    .anim_shown
                    .as_ref()
                    .is_none_or(|(shown, at)| shown != name || *at != idx)
            })
    }

    /// When the cursor next needs a frame, if it ever does on its own.
    pub fn cursor_next_wake(&self) -> Option<Duration> {
        let now = Instant::now();
        let exec = [
            self.cursor.exec_cursor_show_at,
            self.cursor.exec_cursor_deadline,
        ]
        .into_iter()
        .flatten()
        .map(|t| t.saturating_duration_since(now));
        let anim = self
            .cursor
            .animated_frame(self.start_time.elapsed())
            .map(|(_, _, left)| left);
        exec.chain(anim).min()
    }

    pub fn load_xcursor(&mut self, name: &str) -> Option<&CursorFrames> {
        let theme = self.config.cursor_theme.as_deref().unwrap_or("default");
        let size = self.config.cursor_size.unwrap_or(24);
        self.cursor.load_xcursor(name, theme, size)
    }
}

fn load_from_theme(name: &str, theme_name: &str, target_size: u32) -> Option<CursorFrames> {
    let theme = xcursor::CursorTheme::load(theme_name);
    let path = theme.load_icon(name)?;
    let data = std::fs::read(path).ok()?;
    let images = xcursor::parser::parse_xcursor(&data)?;

    let best_size = images
        .iter()
        .map(|img| img.size)
        .min_by_key(|&s| (s as i32 - target_size as i32).unsigned_abs())?;

    let mut frames = Vec::new();
    let mut total_delay: u32 = 0;
    for img in &images {
        if img.size != best_size {
            continue;
        }
        let buffer = MemoryRenderBuffer::from_slice(
            &img.pixels_rgba,
            Fourcc::Argb8888,
            (img.width as i32, img.height as i32),
            1,
            Transform::Normal,
            None,
        );
        let hotspot = Point::from((img.xhot as i32, img.yhot as i32));
        frames.push((buffer, hotspot, img.delay));
        total_delay = total_delay.saturating_add(img.delay);
    }

    if frames.is_empty() {
        return None;
    }

    let total_duration_ms = if frames.len() == 1 || total_delay == 0 {
        0
    } else {
        total_delay
    };

    Some(CursorFrames {
        frames,
        total_duration_ms,
    })
}

fn fallback_frames() -> CursorFrames {
    let buffer = MemoryRenderBuffer::from_slice(
        FALLBACK_CURSOR_RGBA,
        Fourcc::Argb8888,
        (FALLBACK_CURSOR_SIZE, FALLBACK_CURSOR_SIZE),
        1,
        Transform::Normal,
        None,
    );
    let hotspot = Point::from(FALLBACK_CURSOR_HOTSPOT);
    CursorFrames {
        frames: vec![(buffer, hotspot, 0)],
        total_duration_ms: 0,
    }
}
