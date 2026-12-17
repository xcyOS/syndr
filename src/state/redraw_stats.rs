//! Why the compositor redraws: a count of every reason an output was marked
//! dirty and of the frames that followed, read and reset by
//! `syndr msg redraw-stats`. An idle desktop that keeps composing names its
//! cause here (a client committing, an animated cursor, a background tick)
//! instead of needing a profiler on the machine.

use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;

use crate::ipc::protocol::{RedrawCommitter, RedrawReport};

/// Above this many tracked surfaces, dead ones are dropped: the map lives
/// until the next report, which may never come.
const MAX_TRACKED: usize = 256;
/// Committers listed in a report, busiest first.
const TOP_COMMITTERS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RedrawCause {
    CommitWindow,
    CommitWidget,
    CommitLayer,
    CommitLock,
    CommitUnresolved,
    CursorAnimation,
    HeldAction,
    BackgroundAnimation,
    OutputAnimation,
    PendingChunks,
    Frost,
    MarkAll,
}

impl RedrawCause {
    fn name(self) -> &'static str {
        match self {
            Self::CommitWindow => "commit_window",
            Self::CommitWidget => "commit_widget",
            Self::CommitLayer => "commit_layer",
            Self::CommitLock => "commit_lock",
            Self::CommitUnresolved => "commit_unresolved",
            Self::CursorAnimation => "cursor_animation",
            Self::HeldAction => "held_action",
            Self::BackgroundAnimation => "background_animation",
            Self::OutputAnimation => "output_animation",
            Self::PendingChunks => "pending_chunks",
            Self::Frost => "frost",
            Self::MarkAll => "mark_all",
        }
    }
}

#[derive(Debug)]
pub struct RedrawStats {
    since: Instant,
    frames: u64,
    empty_frames: u64,
    causes: BTreeMap<RedrawCause, u64>,
    committers: HashMap<WlSurface, u64>,
}

impl Default for RedrawStats {
    fn default() -> Self {
        Self {
            since: Instant::now(),
            frames: 0,
            empty_frames: 0,
            causes: BTreeMap::new(),
            committers: HashMap::new(),
        }
    }
}

impl RedrawStats {
    pub fn cause(&mut self, cause: RedrawCause) {
        *self.causes.entry(cause).or_default() += 1;
    }

    /// A commit of `root` (the surface's root toplevel, layer or lock
    /// surface) that marked outputs dirty.
    pub fn commit(&mut self, cause: RedrawCause, root: &WlSurface) {
        self.cause(cause);
        if self.committers.len() >= MAX_TRACKED && !self.committers.contains_key(root) {
            self.committers.retain(|surface, _| surface.is_alive());
            if self.committers.len() >= MAX_TRACKED {
                return;
            }
        }
        *self.committers.entry(root.clone()).or_default() += 1;
    }

    pub fn frame(&mut self, drew: bool) {
        if drew {
            self.frames += 1;
        } else {
            self.empty_frames += 1;
        }
    }

    /// The counts since the last report, then a fresh start. `name` turns a
    /// committed root surface into something a person recognises.
    pub fn take(&mut self, name: impl Fn(&WlSurface) -> String) -> RedrawReport {
        let taken = std::mem::take(self);
        let mut committers: Vec<RedrawCommitter> = taken
            .committers
            .iter()
            .map(|(surface, commits)| RedrawCommitter {
                name: if surface.is_alive() {
                    name(surface)
                } else {
                    "(gone)".to_string()
                },
                commits: *commits,
            })
            .collect();
        committers.sort_by(|a, b| b.commits.cmp(&a.commits).then(a.name.cmp(&b.name)));
        committers.truncate(TOP_COMMITTERS);
        RedrawReport {
            seconds: taken.since.elapsed().as_secs_f64(),
            frames: taken.frames,
            empty_frames: taken.empty_frames,
            causes: taken
                .causes
                .into_iter()
                .map(|(cause, n)| (cause.name().to_string(), n))
                .collect(),
            committers,
        }
    }
}
