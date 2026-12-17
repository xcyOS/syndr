//! A popup's commit redraws only the outputs that show its toplevel.

use smithay::utils::Point;

use super::{Fixture, map_window};
use crate::state::output_state;

/// Steam's hidden CEF popups commit at frame rate through
/// xwayland-satellite. A popup was resolved to no window and redrew every
/// output on each commit, so an idle desktop composed at 58 fps.
#[test]
fn a_popup_commit_redraws_only_the_outputs_showing_its_window() {
    let mut f = Fixture::new();
    let shown = f.add_output(1, (1920, 1080));
    let elsewhere = f.add_output(2, (1920, 1080));
    f.state().active_outputs.insert(shown.clone());
    f.state().active_outputs.insert(elsewhere.clone());
    let id = f.add_client();
    let parent = map_window(&mut f, id, "parent", (400, 300));
    output_state(&elsewhere).camera = Point::from((1.0e6, 1.0e6));

    let popup = f.client(id).create_popup(&parent);
    let menu = popup.surface.clone();
    popup.commit();
    f.roundtrip(id);
    let popup = f.client(id).popup(&menu);
    popup.attach_new_buffer();
    popup.ack_last_and_commit();
    f.double_roundtrip(id);

    f.state().redraws_needed.clear();
    let popup = f.client(id).popup(&menu);
    popup.attach_new_buffer();
    popup.commit();
    f.double_roundtrip(id);

    assert!(
        f.state().redraws_needed.contains(&shown),
        "the output showing the window redraws its popup"
    );
    assert!(
        !f.state().redraws_needed.contains(&elsewhere),
        "an output looking elsewhere on the canvas stays idle"
    );
}
