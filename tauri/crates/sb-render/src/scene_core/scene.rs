use std::collections::HashMap;
use std::sync::Arc;

use sb_settings::RenderFilter;
use sb_viewport::{filters_overlap, BoundingBox, DisplayGroups, DrawGroups};
use wgpu::RenderPipeline;

use super::render_key::RenderKey;
use super::{DrawOrder, Renderable, SelectableId};
use crate::gpu_core::RenderPipelineDesc;

/// The two sets of a scene. Each is drawn from a [`DrawList`](super::DrawList) of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RenderSet {
    /// What is lit and casts shadows
    Scene,
    /// What the editor draws over the finished picture, such as gizmos
    Overlay,
}

/// A renderable of one scene. It never means another one, also after that has got its slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RenderableId {
    set: RenderSet,
    slot: u32,
    number: u64,
}

const SLOT_BITS: u32 = 30;
const SLOT_MASK: u32 = (1 << SLOT_BITS) - 1;

impl RenderableId {
    /// What shaders know it by: the set in the 2 highest bits, then the slot. It goes in
    /// [`InstanceData::entity`](super::InstanceData::entity), and [`RenderScene::picked`] takes it back.
    pub fn entity(self) -> u32 {
        (self.set as u32) << SLOT_BITS | self.slot
    }
}

/// Which renderables there were when a picture was drawn, for [`RenderScene::picked`]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment(u64);

/// Everything one viewport can draw. The thread that draws it owns it; others send it [changes](super::scene_changes).
pub struct RenderScene {
    /// The kinds of things that are shown
    pub filter: RenderFilter,
    /// The draw groups that are shown
    pub display: DisplayGroups,
    sets: [Set; 2],
    /// How many renderables were ever added. The number of each is this count when it came.
    added: u64,
    pipeline_numbers: PipelineNumbers,
    /// Whether there may be entries with `is_wireframe_new`
    has_new_wireframes: bool,
}

/// Pipelines are numbered in the order they came, so that a scene is drawn in the same order each time it is loaded
#[derive(Default)]
struct PipelineNumbers(HashMap<RenderPipeline, u32>);

impl PipelineNumbers {
    fn of(&mut self, pipeline: &RenderPipeline) -> u32 {
        let next = self.0.len() as u32;
        *self.0.entry(pipeline.clone()).or_insert(next)
    }
}

/// What the loops over all renderables read is kept apart from the rest, which is only read for those that are drawn
#[derive(Default)]
pub(super) struct Set {
    pub traits: Vec<Traits>,
    pub entries: Vec<Option<Entry>>,
    free: Vec<u32>,
}

pub(super) struct Entry {
    pub renderable: Renderable,
    number: u64,
    /// Once it is made
    pub wireframe: Option<RenderPipeline>,
    is_wireframe_new: bool,
}

pub(super) struct Traits {
    pub bounds: BoundingBox,
    /// For opaque draws
    pub key: RenderKey,
    /// For shadows and maps of the depth. These have far fewer pipelines, so that sorted by the one above they would be in
    /// far more batches, as in the C#.
    pub depth_key: RenderKey,
    pub groups: Option<Arc<DrawGroups>>,
    pub filter: RenderFilter,
    pub order: DrawOrder,
    /// It is neither hidden nor gone
    pub is_drawn: bool,
    pub casts_shadow: bool,
    pub has_depth: bool,
    pub can_glow: bool,
    pub hidden_in_wireframe: bool,
}

impl Default for RenderScene {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderScene {
    pub fn new() -> Self {
        Self {
            filter: RenderFilter::All,
            display: DisplayGroups::default(),
            sets: Default::default(),
            added: 0,
            pipeline_numbers: PipelineNumbers::default(),
            has_new_wireframes: false,
        }
    }

    /// Shows or hides the kinds in `kinds`, and leaves the others as they are
    pub fn show(&mut self, kinds: RenderFilter, shown: bool) {
        self.filter = RenderFilter(if shown { self.filter.0 | kinds.0 } else { self.filter.0 & !kinds.0 });
    }

    /// Hides `kinds` if any of them is shown, and shows all of them otherwise
    pub fn toggle(&mut self, kinds: RenderFilter) {
        self.show(kinds, !filters_overlap(self.filter, kinds));
    }

    pub fn add(&mut self, set: RenderSet, renderable: Renderable) -> RenderableId {
        self.added += 1;
        let number = self.added;
        let traits = Traits::new(&renderable, &mut self.pipeline_numbers);
        let is_wireframe_new = renderable.pipelines.wireframe.is_some();
        self.has_new_wireframes |= is_wireframe_new;
        let entry = Entry { renderable, number, wireframe: None, is_wireframe_new };
        let slot = self.sets[set as usize].add(traits, entry);
        RenderableId { set, slot, number }
    }

    /// False if it is gone already. Drop its [instances](crate::gpu_core::BufferSlot) in the same
    /// [change](super::scene_changes), not on another thread before it: once their room is given out again, another object
    /// is drawn in its place.
    pub fn remove(&mut self, id: RenderableId) -> bool {
        self.set_mut(id.set).remove(id)
    }

    pub fn get(&self, id: RenderableId) -> Option<&Renderable> {
        self.set(id.set).entry(id).map(|entry| &entry.renderable)
    }

    pub(crate) fn has_wireframe(&self, id: RenderableId) -> bool {
        self.set(id.set).entry(id).is_some_and(|entry| entry.wireframe.is_some())
    }

    /// Lets `change` change it. False if it is gone.
    pub fn update(&mut self, id: RenderableId, change: impl FnOnce(&mut Renderable)) -> bool {
        let set = &mut self.sets[id.set as usize];
        let Some(entry) = set.entry_mut(id) else { return false };
        let wireframe = entry.renderable.pipelines.wireframe.clone();
        change(&mut entry.renderable);
        if entry.renderable.pipelines.wireframe != wireframe {
            entry.wireframe = None;
            entry.is_wireframe_new = entry.renderable.pipelines.wireframe.is_some();
            self.has_new_wireframes |= entry.is_wireframe_new;
        }
        let traits = Traits::new(&entry.renderable, &mut self.pipeline_numbers);
        set.traits[id.slot as usize] = traits;
        true
    }

    /// All renderables of a set, also the hidden ones, for selecting with a box
    pub fn iter(&self, set: RenderSet) -> impl Iterator<Item = (RenderableId, &Renderable)> {
        let entries = (0..).zip(&self.set(set).entries);
        entries.filter_map(move |(slot, entry)| {
            let entry = entry.as_ref()?;
            Some((RenderableId { set, slot, number: entry.number }, &entry.renderable))
        })
    }

    /// Ask for it when the picture for a click is drawn
    pub fn moment(&self) -> Moment {
        Moment(self.added)
    }

    /// What a click selects, from the [entity](RenderableId::entity) that was drawn there at a `moment`. `None` where
    /// nothing was drawn, and if what was drawn is gone.
    pub fn picked(&self, entity: u32, moment: Moment) -> Option<SelectableId> {
        let set = self.sets.get((entity >> SLOT_BITS) as usize)?;
        let entry = set.entries.get((entity & SLOT_MASK) as usize)?.as_ref()?;
        entry.renderable.selects.filter(|_| entry.number <= moment.0)
    }

    pub(super) fn set(&self, set: RenderSet) -> &Set {
        &self.sets[set as usize]
    }

    /// What the wireframe view hasn't asked for yet
    pub(super) fn take_new_wireframes(&mut self) -> Vec<(RenderableId, Arc<RenderPipelineDesc>)> {
        if !std::mem::take(&mut self.has_new_wireframes) {
            return Vec::new();
        }
        // The overlay has none
        let set = RenderSet::Scene;
        let take = |(slot, entry): (u32, &mut Option<Entry>)| {
            let entry = entry.as_mut().filter(|entry| entry.is_wireframe_new)?;
            entry.is_wireframe_new = false;
            let desc = entry.renderable.pipelines.wireframe.clone()?;
            Some((RenderableId { set, slot, number: entry.number }, desc))
        };
        (0..).zip(&mut self.set_mut(set).entries).filter_map(take).collect()
    }

    /// Gives a pipeline to those that still are there and want it
    pub(super) fn set_wireframes(
        &mut self,
        ids: &[RenderableId],
        desc: &Arc<RenderPipelineDesc>,
        pipeline: &RenderPipeline,
    ) {
        for id in ids {
            let entry = self.set_mut(id.set).entry_mut(*id);
            if let Some(entry) = entry.filter(|entry| entry.renderable.pipelines.wireframe.as_ref() == Some(desc)) {
                entry.wireframe = Some(pipeline.clone());
            }
        }
    }

    fn set_mut(&mut self, set: RenderSet) -> &mut Set {
        &mut self.sets[set as usize]
    }
}

impl Set {
    fn add(&mut self, traits: Traits, entry: Entry) -> u32 {
        if let Some(slot) = self.free.pop() {
            self.traits[slot as usize] = traits;
            self.entries[slot as usize] = Some(entry);
            return slot;
        }
        let slot = self.entries.len() as u32;
        assert!(slot <= SLOT_MASK, "more renderables than shaders can tell apart");
        self.traits.push(traits);
        self.entries.push(Some(entry));
        slot
    }

    fn remove(&mut self, id: RenderableId) -> bool {
        if self.entry(id).is_none() {
            return false;
        }
        let slot = id.slot as usize;
        self.entries[slot] = None;
        self.traits[slot].is_drawn = false;
        self.traits[slot].groups = None;
        self.free.push(id.slot);
        true
    }

    fn entry(&self, id: RenderableId) -> Option<&Entry> {
        self.entries.get(id.slot as usize)?.as_ref().filter(|entry| entry.number == id.number)
    }

    fn entry_mut(&mut self, id: RenderableId) -> Option<&mut Entry> {
        self.entries.get_mut(id.slot as usize)?.as_mut().filter(|entry| entry.number == id.number)
    }
}

impl Traits {
    fn new(renderable: &Renderable, pipeline_numbers: &mut PipelineNumbers) -> Self {
        let Renderable { mesh, pipelines, order, .. } = renderable;
        let is_prepass = *order == DrawOrder::DepthPrepass;
        let mut key = |pipeline: &RenderPipeline| {
            RenderKey::grouped(is_prepass, mesh.pool, pipeline_numbers.of(pipeline), mesh.format, mesh.geometry)
        };
        let main = key(&pipelines.main);
        let depth = pipelines.shadow.as_ref().or(pipelines.depth.as_ref());
        Self {
            bounds: renderable.bounds,
            key: main,
            depth_key: depth.map_or(main, key),
            groups: renderable.groups.clone(),
            filter: renderable.filter,
            order: *order,
            is_drawn: renderable.visible,
            casts_shadow: pipelines.shadow.is_some(),
            has_depth: pipelines.depth.is_some(),
            can_glow: renderable.can_glow,
            hidden_in_wireframe: renderable.hidden_in_wireframe,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_are_shown_and_hidden() {
        let (piece, light) = (RenderFilter::MapPiece, RenderFilter::Light);
        let both = RenderFilter(piece.0 | light.0);
        let mut scene = RenderScene { filter: piece, ..RenderScene::new() };
        scene.show(light, true);
        scene.show(light, true);
        assert_eq!(scene.filter, both);
        scene.show(piece, false);
        assert_eq!(scene.filter, light);
        // One of them is shown, so both are hidden
        scene.toggle(both);
        assert_eq!(scene.filter, RenderFilter(0));
        scene.toggle(both);
        assert_eq!(scene.filter, both);
        scene.show(RenderFilter::All, true);
        scene.show(light, false);
        assert_eq!(scene.filter, RenderFilter(RenderFilter::All.0 & !light.0));
    }
}
