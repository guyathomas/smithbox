//! A source snapshot to resolve the selected clip and its additive clips.
//! Binder I/O, decompression and HKX decoding are all after the project lock.
use super::Events;
use crate::tae_data::{Animation, PendingAnimationFile, TimeActDef, TimeActEntry, TimeActSource};
use sb_contract::{Result, TaskContext};
use sb_resources::animation_data::{AnimationPackage, AnimationReader, Clip};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

const MAX_IMPORT_DEPTH: usize = 8;

#[derive(Default)]
struct Search(Vec<(i64, Option<Arc<PendingAnimationFile>>)>);

impl Search {
    fn of(source: &TimeActSource, entry: &TimeActEntry, animation: &Animation) -> Self {
        // AC6 action numbers are not animation IDs, even when the package
        // happens to contain a clip of the same number.
        if source.rules.is_behavior() {
            return Self::default();
        }
        let mut wanted = vec![];
        let mut current = (entry, animation);
        let mut seen = HashSet::new();
        for _ in 0..MAX_IMPORT_DEPTH {
            let id = current.0.full_id(source.rules, current.1);
            let clip = current.1.import().map_or(id, |i| i.id);
            if !seen.insert(clip) {
                break;
            }
            wanted.push((clip, source.pending().get(&clip).cloned()));
            if id == clip {
                break;
            }
            let Some((entry, animation)) = source.find_animation(clip) else { break };
            current = (entry, animation.as_ref());
        }
        Self(wanted)
    }
    fn layer(source: &TimeActSource, id: i64) -> Self {
        let mut search =
            source.find_animation(id).map(|(entry, animation)| Self::of(source, entry, animation)).unwrap_or_default();
        if (0..=i64::from(i32::MAX)).contains(&id) && !search.0.iter().any(|(n, _)| *n == id) {
            search.0.push((id, source.pending().get(&id).cloned()));
        }
        search
    }
    fn resolve(&self, package: &AnimationPackage, reader: &AnimationReader) -> Result<Option<Resolved>> {
        for (id, file) in &self.0 {
            let index = package.find_animation(*id as i32);
            if let Some(pending) = file {
                let types = index
                    .and_then(|i| package.compendium(i))
                    .or_else(|| (0..package.animations().len()).find_map(|i| package.compendium(i)));
                let Some(clip) = reader.clip(&pending.bytes, types, package.skeleton())? else { return Ok(None) };
                return Ok(Some(Resolved { index, clip: Arc::new(clip), pending: Some(pending.clone()) }));
            }
            let Some(i) = index else { continue };
            return Ok(package.clip(i).map(|clip| Resolved { index, clip, pending: None }));
        }
        Ok(None)
    }
}

pub struct Request {
    pub uid: u32,
    pub id: i64,
    pub name: String,
    pub events: Arc<Events>,
    selected: Search,
    layers: HashMap<i64, Search>,
}

impl Request {
    pub fn new(source: &TimeActSource, entry: &TimeActEntry, animation: &Animation, def: Option<&TimeActDef>) -> Self {
        let id = entry.full_id(source.rules, animation);
        let events = Events::read(animation, def, entry.big_endian());
        let layers = events.layer_ids().into_iter().map(|id| (id, Search::layer(source, id))).collect();
        Self {
            uid: animation.uid,
            id,
            name: source.animation_name(entry, animation),
            events: Arc::new(events),
            selected: Search::of(source, entry, animation),
            layers,
        }
    }
    pub(crate) fn primary(&self, package: &AnimationPackage, reader: &AnimationReader) -> Result<Option<Resolved>> {
        self.selected.resolve(package, reader)
    }
    pub fn no_clip(&self) -> Take {
        Take {
            uid: self.uid,
            id: self.id,
            name: self.name.clone(),
            events: self.events.clone(),
            selected: None,
            layers: HashMap::new(),
        }
    }
    pub fn decode(
        &self,
        cx: &TaskContext,
        package: Option<&AnimationPackage>,
        reader: &AnimationReader,
    ) -> Result<Take> {
        let mut result = self.no_clip();
        let Some(package) = package else { return Ok(result) };
        result.selected = self.primary(package, reader)?;
        for (id, request) in &self.layers {
            cx.check()?;
            if let Some(found) = request.resolve(package, reader)? {
                result.layers.insert(*id, found.clip);
            }
        }
        Ok(result)
    }
}

#[derive(Clone)]
pub struct Resolved {
    pub(crate) pending: Option<Arc<PendingAnimationFile>>,
    pub index: Option<usize>,
    pub clip: Arc<Clip>,
}

/// Clip absence is a supported state. Events still play or scrub against
/// the fallback thirty-frame clock.
#[derive(Clone)]
pub struct Take {
    pub uid: u32,
    pub id: i64,
    pub name: String,
    pub events: Arc<Events>,
    pub selected: Option<Resolved>,
    pub layers: HashMap<i64, Arc<Clip>>,
}

impl Take {
    pub fn clip(&self) -> Option<&Arc<Clip>> {
        self.selected.as_ref().map(|s| &s.clip)
    }
    pub fn duration(&self) -> f32 {
        self.clip().map(|c| c.duration).filter(|&t| t > 0.).unwrap_or_else(|| self.events.duration())
    }
    pub fn frame_duration(&self) -> f32 {
        self.clip().map(|c| c.frame_duration).filter(|&t| t > 0.).unwrap_or(1. / 30.)
    }
    pub fn stem<'a>(&'a self, package: &'a AnimationPackage) -> Option<&'a str> {
        let entry = package.animations().get(self.selected.as_ref()?.index?)?;
        Some(ed_preview::animation::layers::stem(&entry.name))
    }
}
