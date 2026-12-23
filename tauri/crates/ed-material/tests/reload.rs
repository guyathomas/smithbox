//! Loading again while the user edits and saves. In a file of its own, as it listens to the whole log.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;

use common::project;
use parking_lot::Mutex;
use serde_json::json;
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};

type Hook = Box<dyn FnOnce() + Send>;

/// Runs once, after so many messages in the log.
static HOOK: Mutex<Option<(usize, Hook)>> = Mutex::new(None);
static MESSAGES: AtomicUsize = AtomicUsize::new(0);

struct Log;

impl Subscriber for Log {
    fn enabled(&self, _: &Metadata) -> bool {
        true
    }
    fn new_span(&self, _: &Attributes) -> Id {
        Id::from_u64(1)
    }
    fn record(&self, _: &Id, _: &Record) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn event(&self, _: &Event) {
        let count = MESSAGES.fetch_add(1, Relaxed) + 1;
        let hook = HOOK.lock().take_if(|(after, _)| *after == count);
        if let Some((_, hook)) = hook {
            hook();
        }
    }
    fn enter(&self, _: &Id) {}
    fn exit(&self, _: &Id) {}
}

/// What was read before a save must not stay: it would look like what is on the disk, and the next save would put it there.
#[test]
fn a_save_while_loading_again_is_read() {
    tracing::subscriber::set_global_default(Log).unwrap();
    let world = Arc::new(project("er"));
    let editing = world.clone();
    // Each message is for a damaged material. At the last one everything with such a material is in memory
    MESSAGES.store(0, Relaxed);
    world.load().unwrap();
    let count = MESSAGES.swap(0, Relaxed);
    assert!(count > 0);
    *HOOK.lock() = Some((
        count,
        Box::new(move || {
            let glow = editing.file(r"N:\GR\data\INTERROOT_win64\material\matbin\Glow.matbin");
            editing.set(glow, json!({ "kind": "Set", "path": "ShaderPath", "text": ["mine"] })).unwrap();
            assert!(editing.save().failed.is_empty());
        }),
    ));
    world.load().unwrap();
    assert!(HOOK.lock().is_none());
    let glow = world.file(r"N:\GR\data\INTERROOT_win64\material\matbin\Glow.matbin");
    assert_eq!(world.material(glow).shader_path(), "mine");
}
