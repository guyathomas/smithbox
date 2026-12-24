//! Which renderables a view, a shadow map or a depth map draws

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};

use sb_io::Vector3;
use sb_settings::RenderFilter;
use sb_viewport::{filters_overlap, DisplayGroups, DrawGroups, Frustum};

use super::draw_list::Queue;
use super::render_key::RenderKey;
use super::scene::Traits;
use super::{DrawList, DrawOrder, RenderScene, RenderSet, Renderable, SelectableId};

/// A picture of a scene. Settings are given here, so that a scene has none of its own.
#[derive(Debug, Clone, Copy)]
pub struct View {
    pub frustum: Frustum,
    /// Transparent things are sorted by how far they are from here
    pub eye: Vector3,
    /// `Viewport_Enable_Culling`: leave out what is outside of the frustum
    pub culling: bool,
    /// `Viewport_Depth_Prepass`, and lit as in the game. The shaders of the other modes are so fast that it would cost more
    /// than it saves.
    pub depth_prepass: bool,
    pub look: Look,
}

/// Which of its [pipelines](super::MeshPipelines) each renderable is drawn with
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Look {
    #[default]
    Shaded,
    /// The overlay looks as in `Shaded`
    Wireframe,
    /// For a click. What has no pipeline for it is left out, so that the click goes through to what is behind.
    Picking,
}

impl RenderScene {
    /// Fills `list` with what a view shows of a set
    pub fn list_view(&self, set: RenderSet, view: &View, list: &mut DrawList) {
        let view = match (set, view.look) {
            (RenderSet::Overlay, Look::Wireframe) => &View { look: Look::Shaded, ..*view },
            _ => view,
        };
        let set = self.set(set);
        queue_view(&set.traits, self.shown(self.filter), view, list.clear());
        list.build(&set.entries, |entry| {
            let Renderable { mesh, wireframe_mesh, pipelines, .. } = &entry.renderable;
            match (view.look, &entry.wireframe) {
                (Look::Wireframe, Some(pipeline)) => Some((pipeline, wireframe_mesh.as_ref().unwrap_or(mesh))),
                (Look::Shaded | Look::Wireframe, _) => Some((&pipelines.main, mesh)),
                (Look::Picking, _) => Some((pipelines.picking.as_ref()?, mesh)),
            }
        });
    }

    /// Fills a list for each frustum with what casts a shadow in it, such as those of the parts of the sun's shadow. Lists
    /// without a frustum are emptied. Draw them as [`Part::All`](super::Part::All).
    pub fn list_shadow_casters(&self, frustums: &[Frustum], culling: bool, lists: &mut [DrawList]) {
        assert!(frustums.len() <= lists.len(), "{} frustums for {} lists", frustums.len(), lists.len());
        let set = self.set(RenderSet::Scene);
        let mut queues: Vec<&mut Queue> = lists.iter_mut().map(DrawList::clear).collect();
        queue_shadow_casters(&set.traits, self.shown(self.filter), frustums, culling, &mut queues);
        for list in lists {
            list.build(&set.entries, |entry| {
                Some((entry.renderable.pipelines.shadow.as_ref()?, &entry.renderable.mesh))
            });
        }
    }

    /// Fills `list` with what a map of the depth shows, of the kinds in `filter` and without what is `excluded`. It always
    /// leaves out what is outside of the frustum. Draw it as [`Part::All`](super::Part::All).
    pub fn list_depth_casters(
        &self,
        frustum: &Frustum,
        filter: RenderFilter,
        excluded: &HashSet<SelectableId>,
        list: &mut DrawList,
    ) {
        let set = self.set(RenderSet::Scene);
        let is_excluded = |slot: u32| {
            let selects = set.entries[slot as usize].as_ref().and_then(|entry| entry.renderable.selects);
            selects.is_some_and(|selects| excluded.contains(&selects))
        };
        queue_depth_casters(&set.traits, self.shown(filter), frustum, is_excluded, list.clear());
        list.build(&set.entries, |entry| Some((entry.renderable.pipelines.depth.as_ref()?, &entry.renderable.mesh)));
    }

    /// Another number when something that casts a shadow was added, removed, shown, hidden or moved. A map of them that is
    /// kept, such as the one of where rain falls, must then be drawn again.
    pub fn shadow_caster_signature(&self) -> u64 {
        signature(&self.set(RenderSet::Scene).traits, self.shown(self.filter))
    }

    fn shown(&self, filter: RenderFilter) -> Shown<'_> {
        Shown::new(filter, &self.display)
    }
}

/// What the filter and the draw groups show
pub(super) struct Shown<'a> {
    filter: RenderFilter,
    /// `None` shows everything. As in the C#, `overrides` then don't count either.
    display: Option<&'a DisplayGroups>,
    /// The answer for the groups before. Meshes of one object follow each other and share theirs.
    last: Option<(*const DrawGroups, bool)>,
}

impl<'a> Shown<'a> {
    pub fn new(filter: RenderFilter, display: &'a DisplayGroups) -> Self {
        Self { filter, display: display.mask.is_some().then_some(display), last: None }
    }

    fn by_filter(&self, traits: &Traits) -> bool {
        traits.is_drawn && filters_overlap(traits.filter, self.filter)
    }

    fn by_groups(&mut self, traits: &Traits) -> bool {
        let (Some(display), Some(groups)) = (self.display, traits.groups.as_deref()) else { return true };
        match self.last {
            Some((last, shown)) if std::ptr::eq(last, groups) => shown,
            _ => {
                let shown = display.shows(groups);
                self.last = Some((groups, shown));
                shown
            }
        }
    }
}

pub(super) fn queue_view(all: &[Traits], mut shown: Shown, view: &View, queue: &mut Queue) {
    for (slot, traits) in (0..).zip(all) {
        if !shown.by_filter(traits)
            || (traits.order == DrawOrder::DepthPrepass && !view.depth_prepass)
            || (traits.hidden_in_wireframe && view.look == Look::Wireframe)
            || (view.culling && !view.frustum.shows(&traits.bounds))
            || !shown.by_groups(traits)
        {
            continue;
        }
        let key = match traits.order {
            DrawOrder::DepthPrepass | DrawOrder::Opaque => traits.key,
            DrawOrder::BeforeTransparent => RenderKey::TRANSPARENT,
            DrawOrder::Transparent => RenderKey::back_to_front(view.eye.distance(traits.bounds.center())),
            DrawOrder::ScreenEffect => RenderKey::SCREEN_EFFECT,
            DrawOrder::OnTop => RenderKey::ON_TOP,
        };
        queue.draws.push((key, slot));
        queue.can_glow |= traits.can_glow;
    }
}

pub(super) fn queue_shadow_casters(
    all: &[Traits],
    shown: Shown,
    frustums: &[Frustum],
    culling: bool,
    queues: &mut [&mut Queue],
) {
    for (slot, traits) in shadow_casters(all, shown) {
        for (frustum, queue) in frustums.iter().zip(&mut *queues) {
            if !culling || frustum.shows(&traits.bounds) {
                queue.draws.push((traits.depth_key, slot));
            }
        }
    }
}

pub(super) fn queue_depth_casters(
    all: &[Traits],
    mut shown: Shown,
    frustum: &Frustum,
    is_excluded: impl Fn(u32) -> bool,
    queue: &mut Queue,
) {
    for (slot, traits) in (0..).zip(all) {
        if traits.has_depth
            && shown.by_filter(traits)
            && frustum.shows(&traits.bounds)
            && shown.by_groups(traits)
            && !is_excluded(slot)
        {
            queue.draws.push((traits.depth_key, slot));
        }
    }
}

pub(super) fn signature(all: &[Traits], shown: Shown) -> u64 {
    let mut hash = DefaultHasher::new();
    for (slot, traits) in shadow_casters(all, shown) {
        let (min, max) = (traits.bounds.min, traits.bounds.max);
        (slot, [min.x, min.y, min.z, max.x, max.y, max.z].map(f32::to_bits)).hash(&mut hash);
    }
    hash.finish()
}

/// Wherever they are
fn shadow_casters<'a>(all: &'a [Traits], mut shown: Shown<'a>) -> impl Iterator<Item = (u32, &'a Traits)> {
    let casts =
        move |(_, traits): &(u32, &Traits)| traits.casts_shadow && shown.by_filter(traits) && shown.by_groups(traits);
    (0..).zip(all).filter(casts)
}
