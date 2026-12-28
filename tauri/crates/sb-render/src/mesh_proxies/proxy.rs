use std::sync::{Arc, Weak};

use parking_lot::Mutex;
use sb_viewport::BoundingBox;

use super::placed::PlacedPart;
use super::source::Held;
use super::{MeshLook, MeshPart, MeshScene, MeshSource, SourceLook};
use crate::scene_core::{Pending, RenderScene};

/// One object of a scene: a model, or several that belong together, such as the parts of a character. Dropping it takes it out.
pub struct MeshProxy {
    pub(super) shared: Arc<Shared>,
    _held: Vec<Held>,
}

/// What the thread of the scene also has
pub(super) struct Shared {
    pub scene: Arc<MeshScene>,
    /// For the callbacks that wait for something
    own: Weak<Self>,
    pub state: Mutex<State>,
    changed: Box<dyn Fn() + Send + Sync>,
}

pub(super) struct State {
    look: MeshLook,
    pub sources: Vec<Source>,
    /// Those that have gone, but are still in the scene
    leaving: Vec<PlacedPart>,
    pending: Pending,
}

#[derive(Default)]
pub(super) struct Source {
    look: SourceLook,
    pub parts: Vec<PlacedPart>,
}

impl MeshProxy {
    pub fn new(scene: &Arc<MeshScene>, sources: impl IntoIterator<Item = MeshSource>, look: MeshLook) -> Self {
        Self::with_listener(scene, sources, look, || {})
    }

    /// `changed` is called when meshes have come or gone, as models are loaded and unloaded, on the thread that does that. It should only
    /// leave a message, for whoever wants to show a marker in place of a model without meshes.
    pub fn with_listener(
        scene: &Arc<MeshScene>,
        sources: impl IntoIterator<Item = MeshSource>,
        look: MeshLook,
        changed: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let sources: Vec<_> = sources.into_iter().collect();
        let shared = Arc::new_cyclic(|own| Shared {
            scene: scene.clone(),
            own: own.clone(),
            state: Mutex::new(State {
                look,
                sources: sources.iter().map(|_| Source::default()).collect(),
                leaving: Vec::new(),
                pending: Pending::default(),
            }),
            changed: Box::new(changed),
        });
        scene.register(&shared);
        let connect = |(number, source): (usize, MeshSource)| {
            let shared = Arc::downgrade(&shared);
            source.connect(Box::new(move |parts| {
                if let Some(shared) = shared.upgrade() {
                    shared.arrived(number, parts);
                }
            }))
        };
        let held = sources.into_iter().enumerate().filter_map(connect).collect();
        Self { shared, _held: held }
    }

    pub fn look(&self) -> MeshLook {
        self.shared.state.lock().look.clone()
    }

    /// Changes how it looks or where it is. `change` can't use the proxy.
    pub fn change(&self, change: impl FnOnce(&mut MeshLook)) {
        change(&mut self.shared.state.lock().look);
        self.refresh();
    }

    /// Of the source with this number, in the order they were given
    pub fn source_look(&self, source: usize) -> Option<SourceLook> {
        self.shared.state.lock().sources.get(source).map(|source| source.look.clone())
    }

    /// Changes only one of its models. False if there is no source with this number. `change` can't use the proxy.
    pub fn change_source(&self, source: usize, change: impl FnOnce(&mut SourceLook)) -> bool {
        match self.shared.state.lock().sources.get_mut(source) {
            Some(source) => change(&mut source.look),
            None => return false,
        }
        self.refresh();
        true
    }

    /// Change a live collision layer without replacing its geometry or refreshing unaffected proxies.
    pub fn recolor_collision(&self, source: usize, color: [u8; 4]) {
        {
            let mut state = self.shared.state.lock();
            let Some(source) = state.sources.get_mut(source) else { return };
            if source.look.collision_color == Some(color) {
                return;
            }
            source.look.collision_color = Some(color);
        }
        self.refresh();
    }

    /// Draws it anew after something has changed that it was given, such as its [pose](super::MeshPose)
    pub fn refresh(&self) {
        self.shared.request_refresh();
    }

    /// The meshes of a source that are loaded now, and that its filter shows
    pub fn parts(&self, source: usize) -> Vec<Arc<MeshPart>> {
        let state = self.shared.state.lock();
        state.sources.get(source).into_iter().flat_map(Source::shown).map(|placed| placed.part.clone()).collect()
    }

    /// Whether there is anything to draw. Not while its models are being loaded, and never for a model without triangles.
    pub fn has_triangles(&self) -> bool {
        self.shared.state.lock().shown().any(|placed| !placed.part.indices.is_empty())
    }

    /// Whether all of it that is loaded is in the scene, and there is something
    pub fn is_complete(&self) -> bool {
        let state = self.shared.state.lock();
        let mut drawn = state.shown().filter(|placed| !placed.part.indices.is_empty()).peekable();
        drawn.peek().is_some() && drawn.all(PlacedPart::is_there)
    }

    /// Static model snapshots must wait for the edge copies on cards without
    /// barycentrics, then for the wireframe pipelines to reach the scene.
    pub(crate) fn wireframes_ready(&self, scene: &RenderScene) -> bool {
        let state = self.shared.state.lock();
        let mut drawn = state.shown().filter(|placed| !placed.part.indices.is_empty());
        drawn.all(|placed| placed.mesh.is_some_and(|id| scene.has_wireframe(id)))
    }

    /// Before [`MeshLook::world`]. `None` while nothing is loaded. How a pose moves it and its instances don't count.
    pub fn local_bounds(&self) -> Option<BoundingBox> {
        let state = self.shared.state.lock();
        let of_source = |source: &Source| {
            let attach = source.look.attach;
            source
                .shown()
                .map(|placed| placed.part.bounds.transform(&(placed.part.local_transform * attach)))
                .reduce(BoundingBox::combine)
        };
        state.sources.iter().filter_map(of_source).reduce(BoundingBox::combine)
    }

    pub fn bounds(&self) -> Option<BoundingBox> {
        let world = self.shared.state.lock().look.world;
        self.local_bounds().map(|bounds| bounds.transform(&world))
    }
}

impl Drop for MeshProxy {
    fn drop(&mut self) {
        self.shared.leave();
    }
}

impl Source {
    fn shown(&self) -> impl Iterator<Item = &PlacedPart> {
        self.parts.iter().filter(|placed| self.look.filter.shows(&placed.part))
    }
}

impl State {
    fn shown(&self) -> impl Iterator<Item = &PlacedPart> {
        self.sources.iter().flat_map(Source::shown)
    }
}

impl Shared {
    fn arrived(self: &Arc<Self>, source: usize, parts: &[Arc<MeshPart>]) {
        let mut state = self.state.lock();
        let State { sources, leaving, .. } = &mut *state;
        // None if the proxy is gone
        let Some(source) = sources.get_mut(source) else { return };
        let there = source.parts.iter().map(|placed| Arc::as_ptr(&placed.part));
        if there.eq(parts.iter().map(Arc::as_ptr)) {
            return;
        }
        let new = parts.iter().cloned().map(PlacedPart::new).collect();
        leaving.extend(std::mem::replace(&mut source.parts, new));
        self.request(state, false);
        (self.changed)();
    }

    fn leave(self: &Arc<Self>) {
        let mut state = self.state.lock();
        let sources = std::mem::take(&mut state.sources);
        state.leaving.extend(sources.into_iter().flat_map(|source| source.parts));
        self.request(state, true);
    }

    /// Has the scene changed. What is there already is changed before the next frame. What isn't yet waits its turn, as when a map is
    /// loaded.
    pub fn request_refresh(self: &Arc<Self>) {
        let state = self.state.lock();
        let is_there = state.sources.iter().flat_map(|source| &source.parts).any(PlacedPart::is_there);
        self.request(state, is_there);
    }

    fn request(self: &Arc<Self>, mut state: parking_lot::MutexGuard<State>, is_urgent: bool) {
        if !state.pending.ask(is_urgent) {
            return;
        }
        drop(state);
        let shared = self.clone();
        // If the scene is gone, so is what was in it
        if is_urgent {
            self.scene.changes.send(move |scene, _| shared.refresh(scene, true));
        } else {
            self.scene.changes.send_later(move |scene, _| shared.refresh(scene, false));
        }
    }

    /// For something that is being waited for: asks again when it is there
    pub fn when_ready(&self) -> impl FnOnce() + Send + 'static {
        let own = self.own.clone();
        move || {
            if let Some(shared) = own.upgrade() {
                shared.request_refresh();
            }
        }
    }

    /// On the thread of the scene
    fn refresh(&self, scene: &mut RenderScene, is_urgent: bool) {
        let options = self.scene.options();
        let mut state = self.state.lock();
        let state = &mut *state;
        if !state.pending.take(is_urgent) {
            return;
        }
        for mut placed in state.leaving.drain(..) {
            placed.remove(scene);
        }
        for source in &mut state.sources {
            for placed in &mut source.parts {
                if source.look.filter.shows(&placed.part) {
                    placed.refresh(self, scene, options, &state.look, &source.look);
                } else {
                    placed.remove(scene);
                }
            }
        }
    }
}
