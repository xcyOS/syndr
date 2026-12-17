//! An animated cursor asks for a frame when its image changes, not on every
//! vblank.

use std::time::Duration;

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::memory::MemoryRenderBuffer;
use smithay::input::pointer::{CursorIcon, CursorImageStatus};
use smithay::utils::{Point, Transform};

use super::Fixture;
use crate::state::CursorFrames;

fn frames(delays: &[u32]) -> CursorFrames {
    let pixel = [0u8; 4];
    CursorFrames {
        frames: delays
            .iter()
            .map(|&d| {
                let buffer = MemoryRenderBuffer::from_slice(
                    &pixel,
                    Fourcc::Argb8888,
                    (1, 1),
                    1,
                    Transform::Normal,
                    None,
                );
                (buffer, Point::from((0, 0)), d)
            })
            .collect(),
        total_duration_ms: delays.iter().sum(),
    }
}

#[test]
fn a_frame_and_the_time_it_stays_up_follow_the_delays() {
    let wait = frames(&[50, 30, 20]);
    assert_eq!(wait.frame_at(Duration::from_millis(0)), Some((0, 50)));
    assert_eq!(wait.frame_at(Duration::from_millis(49)), Some((0, 1)));
    assert_eq!(wait.frame_at(Duration::from_millis(50)), Some((1, 30)));
    assert_eq!(wait.frame_at(Duration::from_millis(95)), Some((2, 5)));
    assert_eq!(wait.frame_at(Duration::from_millis(100)), Some((0, 50)));
    let mut still = frames(&[0]);
    still.total_duration_ms = 0;
    assert_eq!(still.frame_at(Duration::from_millis(7)), None);
}

/// The wait cursor held syndr at vblank rate (75 Hz on cx) for as long as it
/// showed: every pass marked every output dirty. Now a composed frame
/// satisfies the cursor until its next frame is due, and a timer wakes for it.
#[test]
fn a_composed_cursor_frame_is_not_drawn_again() {
    let mut f = Fixture::new();
    let state = f.state();
    state.cursor.cursor_buffers.insert(
        CursorIcon::Wait.name().to_string(),
        frames(&[60_000, 60_000]),
    );
    state.cursor.cursor_status = CursorImageStatus::Named(CursorIcon::Wait);
    assert!(state.cursor_redraw_due(), "a frame never composed is due");

    let (name, idx, left) = state
        .cursor
        .animated_frame(state.start_time.elapsed())
        .map(|(name, idx, left)| (name.to_string(), idx, left))
        .expect("the wait cursor animates");
    state.cursor.anim_shown = Some((name.clone(), idx));
    assert!(
        !state.cursor_redraw_due(),
        "the composed frame is still current"
    );
    let wake = state.cursor_next_wake().expect("a wake for the next frame");
    assert!(wake <= left && wake > Duration::from_secs(1), "{wake:?}");

    state.cursor.anim_shown = Some((name, idx + 1));
    assert!(
        state.cursor_redraw_due(),
        "a different frame on screen is stale"
    );
}

#[test]
fn a_static_cursor_never_asks_for_frames() {
    let mut f = Fixture::new();
    let state = f.state();
    state.cursor.cursor_status = CursorImageStatus::default_named();
    assert!(!state.cursor_redraw_due());
    assert_eq!(state.cursor_next_wake(), None);
}
