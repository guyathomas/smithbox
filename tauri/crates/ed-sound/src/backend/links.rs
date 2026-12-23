//! Where the number of a sound in a field of any editor leads: the part of `SoundReferenceHelper.cs` that knows the sounds.

use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::sync::Weak;
use std::thread;

use sb_contract::{ChangedIds, Host, Project, ProjectId, TaskContext};
use sb_core::reference_helpers::{Found, Link, Resolved, Resolver};

use super::commands::{found, index};
use super::{announce, Sounds};

pub(super) struct SoundResolver;

impl Resolver for SoundResolver {
    fn resolve(&self, project: &Project, link: &Link, id: i64) -> Option<Resolved> {
        let Link::Sound { letter } = link else { return None };
        let sounds = project.parts.get::<Sounds>().ok()?;
        let Some(index) = sounds.files.index.get() else {
            return Some(match sounds.index_reader.start(project.id) {
                true => Resolved::Reading,
                false => Resolved::Failed,
            });
        };
        let Ok(number) = u64::try_from(id) else { return Some(Resolved::Found(Vec::new())) };
        let matches = index.find(number, letter.as_ref().and_then(|letter| letter.chars().next()));
        let place = |found: super::commands::FoundSound| Found {
            play: Some(format!("{}/play", found.link)),
            text: found.label,
            command: found.link,
            new_view: None,
        };
        Some(Resolved::Found(found(project, matches).into_iter().map(place).collect()))
    }
}

/// Builds the index in the background, once. A field asks for it again and again, so one that failed isn't tried again before
/// the editor is loaded again; a search does that.
pub(super) struct IndexReader {
    host: Weak<Host>,
    state: AtomicU8,
}

const NOT_ASKED: u8 = 0;
const READING: u8 = 1;
const FAILED: u8 = 2;

impl IndexReader {
    pub fn new(host: Weak<Host>) -> Self {
        Self { host, state: AtomicU8::new(NOT_ASKED) }
    }

    /// False when it failed.
    fn start(&self, project: ProjectId) -> bool {
        if let Err(state) = self.state.compare_exchange(NOT_ASKED, READING, Relaxed, Relaxed) {
            return state != FAILED;
        }
        let Some(host) = self.host.upgrade() else { return false };
        thread::spawn(move || {
            let cx = TaskContext::detached(&host, Some(project));
            // It says itself why it failed
            let has_failed = index(&cx).is_err();
            // The project may be closed
            let _ = cx.read(|project| {
                if has_failed {
                    project.parts.get::<Sounds>()?.index_reader.state.store(FAILED, Relaxed);
                }
                announce(project, Vec::new(), ChangedIds::All);
                Ok(())
            });
        });
        true
    }
}
