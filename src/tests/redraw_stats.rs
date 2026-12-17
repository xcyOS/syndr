//! `syndr msg redraw-stats` names what keeps an idle desktop composing.

use super::{Fixture, map_window};
use crate::ipc::dispatch;
use crate::ipc::protocol::{Request, Response};

/// cx kept syndr at 38% of a core with Steam closed and no way to tell which
/// client or effect drove the frames. The report counts each commit against
/// the window that made it and starts over after every read.
#[test]
fn a_committing_window_is_named_and_the_report_resets() {
    let mut f = Fixture::new();
    let shown = f.add_output(1, (1920, 1080));
    f.state().active_outputs.insert(shown);
    let id = f.add_client();
    let surface = map_window(&mut f, id, "busy-app", (400, 300));
    let _ = dispatch(Request::RedrawStats, f.state());

    for _ in 0..5 {
        let window = f.client(id).window(&surface);
        window.attach_new_buffer();
        window.commit();
        f.double_roundtrip(id);
    }

    let Ok(Response::RedrawStats(report)) = dispatch(Request::RedrawStats, f.state()) else {
        panic!("expected a RedrawStats reply");
    };
    assert_eq!(report.causes.get("commit_window"), Some(&5));
    let busiest = report.committers.first().expect("a committer");
    assert_eq!(busiest.name, "window busy-app");
    assert_eq!(busiest.commits, 5);

    let Ok(Response::RedrawStats(again)) = dispatch(Request::RedrawStats, f.state()) else {
        panic!("expected a RedrawStats reply");
    };
    assert!(again.causes.is_empty(), "a read resets: {:?}", again.causes);
    assert!(again.committers.is_empty());
}
