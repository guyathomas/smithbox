//! Loading a sound bank can take longer than the shot that uses it.
//! Keep the presenter and cut preparation independent of that I/O.
//! A worker has no strong reference to the scene or to its cache.
use super::{stamp, Entry, Id};
use ed_sound::backend::{load_bank, Player, SoundFiles, Sounds};
use sb_contract::{AppError, DocId, Result, TaskContext};
use sb_settings::{Localization, Settings};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, OnceLock, Weak},
};

type Revision = (DocId, DocId, Option<u32>);

#[derive(Default)]
struct Resolved {
    label: Option<String>,
    entries: Vec<Entry>,
}

pub(in super::super) struct Sources {
    revision: Revision,
    files: Weak<SoundFiles>,
    events: HashMap<Id, OnceLock<Resolved>>,
}

impl Sources {
    /// None while the sound is still loading, empty if there is no match.
    pub fn get(&self, key: Id) -> Option<&[Entry]> {
        Some(&self.events.get(&key)?.get()?.entries)
    }

    pub fn label(&self, key: Id) -> Option<&str> {
        self.events.get(&key)?.get()?.label.as_deref()
    }

    pub fn load(
        cx: &TaskContext,
        keys: impl Iterator<Item = Id>,
        reuse: Option<Arc<Self>>,
    ) -> Result<Option<(Arc<Self>, Arc<Player>)>> {
        let mut seen = HashSet::new();
        let keys = keys.filter(|&key| seen.insert(key)).collect::<Vec<_>>();
        if keys.is_empty() {
            return Ok(None);
        }
        let Some((revision, files, player)) = cx.read(|p| {
            let Some(revision) = stamp(p) else { return Ok(None) };
            let sounds = p.parts.get::<Sounds>()?;
            Ok(Some((revision, sounds.files().clone(), sounds.player().clone())))
        })?
        else {
            return Ok(None);
        };
        if let Some(cached) = reuse.filter(|s| {
            s.revision == revision
                && s.files.ptr_eq(&Arc::downgrade(&files))
                && keys.len() == s.events.len()
                && keys.iter().all(|key| s.events.contains_key(key))
        }) {
            return Ok(Some((cached, player)));
        }
        let out = Arc::new(Self {
            revision,
            files: Arc::downgrade(&files),
            events: keys.iter().map(|&key| (key, OnceLock::new())).collect(),
        });
        let destination = Arc::downgrade(&out);
        let independent = TaskContext::detached(cx.host(), Some(cx.project()?));
        std::thread::Builder::new().name("Cutscene sound banks".into()).spawn(move || {
            let cx = &independent;
            let check = || {
                if destination.strong_count() == 0 {
                    return Err(AppError::cancelled());
                }
                cx.check()
            };
            for key in keys {
                if check().is_err() {
                    break;
                }
                let choices = resolve(cx, &files, revision, key, &check).unwrap_or_else(|error| {
                    if check().is_ok() {
                        tracing::debug!("Cannot prepare cutscene sound {}: {error}", key.0);
                    }
                    Resolved::default()
                });
                let Some(cache) = destination.upgrade() else { break };
                if choices.label.is_none()
                    && cx.shared().get::<Settings>().cutscene_editor.CutsceneEditor_Diagnostics_Log
                {
                    let words = cx.shared().get::<Localization>();
                    let letter = key.1.unwrap_or('?').to_string();
                    tracing::info!("{}", words.format("CUTSCENE_Sound_Log_Missing", &[&key.0, &letter]));
                }
                let _ = cache.events[&key].set(choices);
            }
        })?;
        Ok(Some((out, player)))
    }
}

fn resolve(
    cx: &TaskContext,
    files: &Arc<SoundFiles>,
    revision: Revision,
    key: Id,
    check: &dyn Fn() -> Result<()>,
) -> Result<Resolved> {
    let Some(found) = files.find_event_number(check, key.0, key.1)? else { return Ok(Resolved::default()) };
    let Some(bank) = files.banks.get(found.bank) else { return Ok(Resolved::default()) };
    check()?;
    if !cx.read(|p| Ok(stamp(p) == Some(revision) && Arc::ptr_eq(p.parts.get::<Sounds>()?.files(), files)))? {
        return Ok(Resolved::default());
    }
    let loaded = load_bank(cx, bank.id)?;
    let Some(event) = loaded.find_event(&found.event) else { return Ok(Resolved::default()) };
    check()?;
    cx.read(|p| {
        let sounds = p.parts.get::<Sounds>()?;
        if stamp(p) != Some(revision)
            || !Arc::ptr_eq(sounds.files(), files)
            || sounds.loaded(found.bank).is_none_or(|new| !Arc::ptr_eq(new, &loaded))
        {
            return Ok(Resolved::default());
        }
        let entries = loaded.events[event]
            .sounds
            .iter()
            .filter_map(|&index| Some((loaded.sound_id(index), sounds.source(found.bank, &loaded, index)?)))
            .collect();
        Ok(Resolved { label: Some(format!("{} ({})", found.event, bank.label())), entries })
    })
}
