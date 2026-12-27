//! Animations of the models that a viewport shows, and the panel that lists and plays them. C#: `AnimationPreviewPanel`. See
//! `docs/formats/core-preview-tools.md`.

mod loaded;
mod panel;

use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use indexmap::IndexMap;
use parking_lot::Mutex;
use sb_contract::event::ViewportChange;
use sb_contract::{Host, Registry};
use sb_io::numerics::Matrix4x4;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_render::animation::Animator;
use sb_render::mesh_proxies::MeshProxy;
use sb_render::scene_core::SceneResources;
use sb_render::viewport_host::{Stage, ViewportHandle};
use sb_resources::animation_data::{is_supported_game, AnimationPackage, ModelKind};
use sb_settings::Settings;

use crate::composition::{AnimatedPart, Attachment};
use loaded::{Loading, ModelFile, Models};

pub use panel::{AnimationAction, AnimationPanel, AnimationRow, PanelState, Playback};

/// Beginning many animations at once is spread over the frames
const START_BUDGET: Duration = Duration::from_millis(8);

pub fn register(r: &mut Registry) {
    panel::register(r);
}

/// A model in the viewport that can be animated. C#: `AnimationTarget`.
#[derive(Clone)]
pub struct AnimatedObject {
    /// What the editor knows it by. Another object with the same key takes its place.
    pub key: u64,
    /// Such as `c2041`
    pub model: String,
    pub kind: ModelKind,
    pub project: ProjectModel,
    /// The file that the model is in
    pub container: VfsPath,
    /// When it is gone, the animation ends.
    pub mesh: Weak<MeshProxy>,
    /// The sources of the mesh that are the model itself. None for a character that is only its parts.
    pub sources: Vec<usize>,
    /// What else of the mesh goes along
    pub parts: Vec<AnimatedPart>,
    /// Another model whose animations it plays
    pub animation_source: Option<String>,
}

type Select = Box<dyn Fn(&AnimationPackage) -> Option<usize> + Send>;

/// The animations of one viewport. All clones are the same. The [owner](sb_render::viewport_host::ViewportOwner) of the viewport calls
/// [`update`](Self::update) before each picture.
#[derive(Clone)]
pub struct AnimationPreviews(Arc<Inner>);

struct Inner {
    host: Arc<Host>,
    viewport: ViewportHandle,
    resources: Arc<SceneResources>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    models: Models,
    active: IndexMap<u64, Active>,
    /// These wait for their model
    pending: Vec<Pending>,
    /// What the panel is about
    shown: Option<AnimatedObject>,
    /// Those that a command has moved since the last update
    moved: Vec<u64>,
}

struct Pending {
    object: AnimatedObject,
    select: Select,
    holds_first_frame: bool,
}

struct Active {
    object: AnimatedObject,
    animator: Animator,
    parts: Vec<(usize, Animator)>,
    attached: Vec<Attached>,
}

/// Something that hangs on a node as a whole, such as a weapon
struct Attached {
    source: usize,
    /// Where it was before the animation
    rest: Matrix4x4,
    usual: (usize, Matrix4x4),
    now: (usize, Matrix4x4),
}

/// What [`AnimationPreviews::update`] has done
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Updated {
    /// The keys of what stands differently now. One without an [animator](AnimationPreviews::with_animator) is at rest again.
    pub moved: Vec<u64>,
    /// Whether the next picture will be another one. Else the viewport can rest.
    pub is_moving: bool,
}

/// The open ones, for the commands of the panel
#[derive(Default)]
struct Open(Mutex<Vec<Weak<Inner>>>);

impl AnimationPreviews {
    pub fn new(stage: &Stage) -> Self {
        let inner = Arc::new(Inner {
            host: stage.host.clone(),
            viewport: stage.viewport.clone(),
            resources: stage.card.resources.clone(),
            state: Mutex::default(),
        });
        let open = stage.host.shared.get::<Open>();
        let mut open = open.0.lock();
        open.retain(|other| other.strong_count() > 0);
        open.push(Arc::downgrade(&inner));
        Self(inner)
    }

    pub fn is_supported(project: &ProjectModel) -> bool {
        is_supported_game(project.descriptor.project_type)
    }

    /// Lets time go on, begins what was asked for and has its model now, and ends what is gone
    pub fn update(&self, seconds: f32) -> Updated {
        let mut state = self.0.state.lock();
        let state = &mut *state;
        let (mut is_news, has_left) = self.start_pending(state);
        let gone = |active: &Active| active.object.mesh.strong_count() == 0;
        let ended: Vec<_> = state.active.iter().filter(|(_, active)| gone(active)).map(|(key, _)| *key).collect();
        for key in ended {
            state.stop(key);
            is_news = true;
        }
        for (key, active) in &mut state.active {
            let was_playing = active.animator.is_playing();
            if active.animator.update(seconds) {
                active.show();
                state.moved.push(*key);
            }
            is_news |= was_playing != active.animator.is_playing();
        }
        let is_moving = has_left || state.active.values().any(|active| active.animator.is_playing());
        let mut moved = std::mem::take(&mut state.moved);
        moved.sort_unstable();
        moved.dedup();
        if is_news {
            self.0.tell();
        }
        Updated { moved, is_moving }
    }

    /// Whether anything has begun, and whether there was no time for more
    fn start_pending(&self, state: &mut State) -> (bool, bool) {
        let begun = Instant::now();
        let (mut has_begun, mut has_left) = (false, false);
        // From the last, as those that go leave the ones before them where they are
        for place in (0..state.pending.len()).rev() {
            if begun.elapsed() >= START_BUDGET {
                has_left = true;
                break;
            }
            let object = &state.pending[place].object;
            let load = self.0.load_model(&mut state.models, object);
            if !load.is_done() || !self.0.are_parts_there(&mut state.models, object) {
                continue;
            }
            let Pending { object, select, holds_first_frame } = state.pending.remove(place);
            has_begun = true;
            let animation = load.get().and_then(|model| select(&model.package));
            if let Some(animation) = animation.filter(|_| object.mesh.strong_count() > 0) {
                self.0.play(state, object, animation, holds_first_frame);
            }
        }
        if has_begun {
            state.release_unused();
        }
        (has_begun, has_left)
    }

    /// Plays an animation as soon as the model is loaded, in place of what was asked for before. `select` picks its number in the
    /// package. With `holds_first_frame` it only stands so.
    pub fn queue(
        &self,
        object: AnimatedObject,
        select: impl Fn(&AnimationPackage) -> Option<usize> + Send + 'static,
        holds_first_frame: bool,
    ) {
        let mut state = self.0.state.lock();
        self.0.queue(&mut state, object, Box::new(select), holds_first_frame);
    }

    /// Lets the panel show the animations of an object, usually the selected one
    pub fn show(&self, object: Option<AnimatedObject>) {
        let mut state = self.0.state.lock();
        let what = |object: &AnimatedObject| (object.key, ModelFile::of(object), object.mesh.clone());
        let is_same = match (state.shown.as_ref().map(what), object.as_ref().map(what)) {
            (Some((key, file, mesh)), Some((other_key, other_file, other_mesh))) => {
                key == other_key && file == other_file && mesh.ptr_eq(&other_mesh)
            }
            (None, None) => true,
            _ => false,
        };
        if !is_same {
            state.shown = object;
            state.release_unused();
            self.0.tell();
        }
    }

    /// For what the panel doesn't have, such as layers. Call [`refresh`](Self::refresh) after a change. `use_it` can't use the previews.
    /// `None` if the object plays nothing.
    pub fn with_animator<R>(&self, key: u64, use_it: impl FnOnce(&mut Animator) -> R) -> Option<R> {
        self.0.state.lock().active.get_mut(&key).map(|active| use_it(&mut active.animator))
    }

    /// Shows a change of the animator without waiting for the next frame
    pub fn refresh(&self, key: u64) {
        let mut state = self.0.state.lock();
        if let Some(active) = state.active.get_mut(&key) {
            if active.animator.update(0.0) {
                active.show();
                state.moved.push(key);
            }
        }
    }

    /// Hangs a part of an object, such as a weapon, on another node. False if it isn't one that hangs, or there is no such node.
    pub fn attach(&self, key: u64, source: usize, place: &Attachment) -> bool {
        let mut state = self.0.state.lock();
        let Some(active) = state.active.get_mut(&key) else { return false };
        let node = active.animator.rig().find_node(&place.node);
        node.is_some_and(|node| active.attach(source, |_| (node, place.offset)))
    }

    /// Hangs it back to where it was at first
    pub fn reset_attachment(&self, key: u64, source: usize) {
        if let Some(active) = self.0.state.lock().active.get_mut(&key) {
            active.attach(source, |attached| attached.usual);
        }
    }

    pub fn stop(&self, key: u64) {
        self.0.state.lock().stop(key);
        self.0.tell();
    }

    pub fn stop_all(&self) {
        self.0.state.lock().stop_all();
        self.0.tell();
    }
}

impl Inner {
    /// For the page, and so that the viewport looks for changes
    fn tell(&self) {
        self.viewport.changed();
        self.viewport.tell(&self.host, ViewportChange::Animation);
    }

    fn load_model(self: &Arc<Self>, models: &mut Models, object: &AnimatedObject) -> Arc<Loading<loaded::LoadedModel>> {
        let (inner, settings) = (Arc::downgrade(self), self.host.shared.get::<Settings>());
        models.model(object, &settings, move || {
            if let Some(inner) = inner.upgrade() {
                inner.tell();
            }
        })
    }

    /// Armor can have hundreds of megabytes of textures to skip, so its bones are read on another thread too.
    fn are_parts_there(self: &Arc<Self>, models: &mut Models, object: &AnimatedObject) -> bool {
        let settings = self.host.shared.get::<Settings>();
        let mut all = true;
        for part in object.parts.iter().filter(|part| part.attachment.is_none()) {
            let inner = Arc::downgrade(self);
            let load = models.part(object, part, &settings, move || {
                if let Some(inner) = inner.upgrade() {
                    inner.tell();
                }
            });
            all &= load.is_none_or(|load| load.is_done());
        }
        all
    }

    fn queue(self: &Arc<Self>, state: &mut State, object: AnimatedObject, select: Select, holds_first_frame: bool) {
        // An earlier one could be there last, and take its place
        state.pending.retain(|pending| pending.object.key != object.key);
        self.load_model(&mut state.models, &object);
        self.are_parts_there(&mut state.models, &object);
        state.pending.push(Pending { object, select, holds_first_frame });
        self.tell();
    }

    fn play(self: &Arc<Self>, state: &mut State, object: AnimatedObject, animation: usize, holds_first_frame: bool) {
        let key = object.key;
        let is_other = |active: &Active| !active.object.mesh.ptr_eq(&object.mesh);
        if state.active.get(&key).is_some_and(is_other) {
            state.stop(key);
        }
        if !state.active.contains_key(&key) {
            let Some(model) = state.models.find(&object).and_then(|load| load.get().cloned()) else { return };
            let active = match Active::new(&self.resources, &state.models, object, &model) {
                Ok(Some(active)) => active,
                Ok(None) => return,
                Err(error) => return tracing::error!("{error}"),
            };
            state.active.insert(key, active);
        }
        let active = &mut state.active[&key];
        if active.animator.play_animation(animation) {
            active.animator.set_playing(!holds_first_frame);
            active.animator.update(0.0);
            active.begin();
            state.moved.push(key);
        } else if active.animator.clip().is_none() {
            state.stop(key);
        }
    }
}

impl State {
    fn stop(&mut self, key: u64) {
        if let Some(active) = self.active.shift_remove(&key) {
            active.end();
            self.moved.push(key);
            self.release_unused();
        }
    }

    fn stop_all(&mut self) {
        self.pending.clear();
        for (key, active) in std::mem::take(&mut self.active) {
            active.end();
            self.moved.push(key);
        }
        // Also when nothing was playing, so that a file that was saved since then is read again
        self.release_unused();
    }

    fn release_unused(&mut self) {
        let used = self.active.values().map(|active| &active.object);
        let used: Vec<_> = used.chain(self.pending.iter().map(|pending| &pending.object)).map(ModelFile::of).collect();
        self.models.release(&used);
    }

    fn counts(&self) -> [usize; 3] {
        let playing = self.active.values().filter(|active| active.animator.is_playing()).count();
        [self.pending.len(), playing, self.active.len() - playing]
    }
}

impl Active {
    /// `None` if there is nothing to animate
    fn new(
        resources: &SceneResources,
        models: &Models,
        object: AnimatedObject,
        model: &loaded::LoadedModel,
    ) -> Result<Option<Self>, sb_render::gpu_core::OutOfMemory> {
        let Some(mesh) = object.mesh.upgrade() else { return Ok(None) };
        let animator = Animator::of_package(Some(resources), model.rig.clone(), model.package.clone())?;
        let mut parts = Vec::new();
        let mut attached = Vec::new();
        for part in &object.parts {
            match &part.attachment {
                Some(place) => {
                    let node = model.rig.find_node(&place.node);
                    if let Some((node, look)) = node.zip(mesh.source_look(part.source)) {
                        let place = (node, place.offset);
                        attached.push(Attached { source: part.source, rest: look.attach, usual: place, now: place });
                    }
                }
                // One that can't be read stays as it is at rest
                None => {
                    if let Some(rig) = models.part_rig(part) {
                        parts.push((part.source, Animator::following(Some(resources), rig, &animator)?));
                    }
                }
            }
        }
        let is_empty = object.sources.is_empty() && parts.is_empty() && attached.is_empty();
        Ok((!is_empty).then_some(Self { object, animator, parts, attached }))
    }

    /// Lets the mesh follow the animators
    fn begin(&mut self) {
        let Some(mesh) = self.object.mesh.upgrade() else { return };
        for source in &self.object.sources {
            mesh.change_source(*source, |look| look.pose = Some(self.animator.pose()));
        }
        for (source, part) in &mut self.parts {
            part.follow(&self.animator);
            mesh.change_source(*source, |look| look.pose = Some(part.pose()));
        }
        self.place_attached(&mesh);
    }

    /// After the animator has moved
    fn show(&mut self) {
        let Some(mesh) = self.object.mesh.upgrade() else { return };
        let mut is_told = !self.object.sources.is_empty() && self.animator.has_rigid_meshes();
        for (_, part) in &mut self.parts {
            part.follow(&self.animator);
            is_told |= part.has_rigid_meshes();
        }
        self.place_attached(&mesh);
        if is_told && self.attached.is_empty() {
            mesh.refresh();
        }
    }

    fn place_attached(&self, mesh: &MeshProxy) {
        for Attached { source, now: (node, offset), .. } in &self.attached {
            mesh.change_source(*source, |look| look.attach = *offset * self.animator.node_world()[*node]);
        }
    }

    fn attach(&mut self, source: usize, place: impl FnOnce(&Attached) -> (usize, Matrix4x4)) -> bool {
        let Some(attached) = self.attached.iter_mut().find(|attached| attached.source == source) else { return false };
        let place = place(attached);
        if attached.now != place {
            attached.now = place;
            if let Some(mesh) = self.object.mesh.upgrade() {
                self.place_attached(&mesh);
            }
        }
        true
    }

    /// Everything stands as it did before
    fn end(self) {
        let Some(mesh) = self.object.mesh.upgrade() else { return };
        for source in self.object.sources.iter().copied().chain(self.parts.iter().map(|(source, _)| *source)) {
            mesh.change_source(source, |look| look.pose = None);
        }
        for attached in &self.attached {
            mesh.change_source(attached.source, |look| look.attach = attached.rest);
        }
    }
}
