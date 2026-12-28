//! Shared animation transport for model, map and character previews.
//! Drawings own targets and proxies. One controller per viewport keeps active poses playing even
//! while another target is selected or the tool is closed.
mod actor;
mod commands;
mod drive;
mod landmarks;
pub mod layers;
mod path;
mod queue;
mod target;

pub use actor::Actor;
pub use commands::{attach, controller, register};
pub use drive::{Binding, Drive, RiggedPart};
pub use landmarks::{Landmarks, RigLabel};
pub use path::PathDisplay;
pub use queue::Ticket;
pub use target::{Loaded, Source, Target};

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Weak};
use std::time::Instant;

use crate::composition::Attachment;
use parking_lot::{Mutex, RwLock};
use sb_contract::{AppError, Result, TaskContext};
use sb_render::animation::ModelAnimator;
use sb_render::gpu_core::BufferPool;
use sb_render::presenter::Change;
use sb_render::viewport_host::{Stage, ViewportHandle};
use sb_resources::animation_data::AnimationPackage;

struct Active {
    target: Weak<Target>,
    data: Arc<Loaded>,
    drive: Drive,
    last: Instant,
}

/// A decoded clip and any new GPU resources it needs. Constructing one
/// never disturbs the current pose, even if a caller cancels a load.
pub struct Prepared {
    target: Arc<Target>,
    data: Arc<Loaded>,
    index: usize,
    drive: Option<Drive>,
}

struct Cache {
    target: u32,
    data: Option<Arc<Loaded>>,
}

#[derive(Default)]
struct Library {
    last: Option<Cache>,
    /// A crowd can use the same rig and cached clips, but never the same GPU pose.
    shared: HashMap<target::SharedRig, Option<Weak<Loaded>>>,
}

/// A catalog for the last selected model, plus the models still playing. The only lock held
/// during I/O is the loader's, which the render thread never takes.
pub struct Controller {
    viewport: ViewportHandle,
    bones: Arc<BufferPool>,
    selection: RwLock<Weak<Target>>,
    // A stop can discard the cache while an in-flight loader is waiting for a project read.
    // Never wait for the loader's mutex while holding the project write lock.
    loaded: RwLock<Arc<Mutex<Library>>>,
    active: Mutex<BTreeMap<u32, Active>>,
    selection_change: AtomicU32,
    queue: Mutex<queue::Queue>,
    revision: AtomicU32,
    presented: AtomicU32,
}

impl Controller {
    pub fn new(stage: &Stage) -> Arc<Self> {
        Arc::new(Self {
            viewport: stage.viewport.clone(),
            bones: stage.card.resources.bones.clone(),
            selection: RwLock::default(),
            loaded: RwLock::default(),
            active: Mutex::default(),
            selection_change: AtomicU32::new(0),
            queue: Mutex::default(),
            revision: AtomicU32::new(0),
            presented: AtomicU32::new(0),
        })
    }

    pub fn select(&self, target: Option<&Arc<Target>>) {
        let mut current = self.selection.write();
        let selected = target.map_or_else(Weak::default, Arc::downgrade);
        if !Weak::ptr_eq(&current, &selected) {
            *current = selected;
            self.selection_change.fetch_add(1, Ordering::Release);
        }
    }

    pub fn selected(&self) -> Option<Arc<Target>> {
        self.selection.read().upgrade()
    }

    fn selected_as(&self, id: u32) -> Result<Arc<Target>> {
        self.selected()
            .filter(|current| current.id == id)
            .ok_or_else(|| AppError::conflict("The selected model changed"))
    }

    pub fn revision(&self) -> u32 {
        self.revision.load(Ordering::Acquire)
    }

    pub fn advance(&self, now: Instant) -> Change {
        let mut moving = false;
        let mut changed = false;
        self.active.lock().retain(|_, item| {
            let Some(_target) = item.target.upgrade() else {
                changed = true;
                return false;
            };
            let elapsed = now.saturating_duration_since(item.last).as_secs_f32();
            item.last = now;
            changed |= item.drive.update(elapsed);
            moving |= item.drive.animator.is_playing();
            true
        });
        if changed {
            self.revision.fetch_add(1, Ordering::Release);
        }
        let revision = self.revision();
        changed |= self.presented.swap(revision, Ordering::Relaxed) != revision;
        if moving {
            Change::Moving
        } else if changed {
            Change::Still
        } else {
            Change::None
        }
    }

    pub fn load(&self, cx: &TaskContext, target: &Target) -> Result<Option<Arc<Loaded>>> {
        let library = self.loaded.read().clone();
        let mut library = library.lock();
        cx.check()?;
        // Another instance of this rig may have reloaded since this pose started.
        if let Some(active) = self.active.lock().get(&target.id) {
            return Ok(Some(active.data.clone()));
        }
        if let Some(item) = &library.last {
            if item.target == target.id {
                return Ok(item.data.clone());
            }
        }
        let key = target.shared_rig();
        if let Some(shared) = key.as_ref().and_then(|key| library.shared.get(key)) {
            match shared {
                None => return Ok(None),
                Some(weak) if weak.strong_count() > 0 => {
                    if let Some(value) = weak.upgrade() {
                        return Ok(Some(value));
                    }
                }
                _ => (),
            }
        }
        let data = target.load(cx)?.map(Arc::new);
        if let Some(key) = key {
            library.shared.insert(key, data.as_ref().map(Arc::downgrade));
        }
        library.last = Some(Cache { target: target.id, data: data.clone() });
        Ok(data)
    }

    pub fn clear_library(&self) {
        *self.loaded.write() = Arc::default();
    }

    pub fn with_animator<T>(&self, target: &Target, f: impl FnOnce(&ModelAnimator) -> T) -> Option<T> {
        self.active.lock().get(&target.id).map(|item| f(&item.drive.animator))
    }

    /// Apply a transport change and publish the pose before the next redraw. A
    /// viewer completing a load can supply its ticket to avoid changing an
    /// animation picked manually in the meantime.
    pub fn adjust<T>(
        &self,
        target: &Target,
        ticket: Option<&Ticket>,
        change: impl FnOnce(&mut ModelAnimator) -> T,
    ) -> Option<T> {
        let queue = self.queue.lock();
        if ticket.is_some_and(|ticket| !queue.pending(ticket, target.id, self.selection_change.load(Ordering::Acquire)))
        {
            return None;
        }
        let mut all = self.active.lock();
        let active = all.get_mut(&target.id)?;
        let value = change(&mut active.drive.animator);
        active.last = Instant::now();
        active.drive.update(0.0);
        drop(all);
        drop(queue);
        self.changed();
        Some(value)
    }

    /// A missing clip leaves a bind pose, unless another request has already
    /// taken its place. Return whether the request was still current.
    pub fn missing(&self, target: &Target, ticket: &Ticket) -> bool {
        let mut queue = self.queue.lock();
        if !queue.pending(ticket, target.id, self.selection_change.load(Ordering::Acquire)) {
            return false;
        }
        queue.stop(Some(target.id));
        self.active.lock().remove(&target.id);
        drop(queue);
        self.changed();
        true
    }

    pub fn queue(&self, ids: impl IntoIterator<Item = u32>) -> Ticket {
        self.queue.lock().enqueue(ids, None)
    }

    fn pending(&self, queue: &queue::Queue, ticket: &Ticket, id: u32) -> Result<bool> {
        let current = queue.pending(ticket, id, self.selection_change.load(Ordering::Acquire));
        if !current && ticket.selection.is_some() {
            return Err(AppError::conflict("A newer animation request replaced this one"));
        }
        Ok(current)
    }

    /// Decode on the task thread before disturbing the existing pose. Switching clips retains
    /// transport settings, weapon anchors and GPU allocations on the same rig.
    pub fn play(
        &self,
        cx: &TaskContext,
        target: &Arc<Target>,
        choose: impl FnOnce(&AnimationPackage) -> Option<usize>,
        hold: bool,
        ticket: &Ticket,
    ) -> Result<bool> {
        if !self.pending(&self.queue.lock(), ticket, target.id)? {
            return Ok(false);
        }

        let Some(item) = self.prepare(cx, target, choose)? else { return Ok(false) };
        cx.check()?;
        self.start(item, hold, ticket)
    }

    /// Decode and allocate outside the project lock. Call start only after
    /// checking the document, selected object, and viewport lease again.
    pub fn prepare(
        &self,
        cx: &TaskContext,
        target: &Arc<Target>,
        choose: impl FnOnce(&AnimationPackage) -> Option<usize>,
    ) -> Result<Option<Prepared>> {
        let Some(data) = self.load(cx, target)? else { return Ok(None) };
        let Some(index) = choose(&data.package) else { return Ok(None) };
        let unreadable = || AppError::invalid("The selected animation is unreadable");
        data.package.clip(index).ok_or_else(unreadable)?;
        cx.check()?;
        let reuse = self.active.lock().get(&target.id).is_some_and(|item| Arc::ptr_eq(&item.data, &data));
        let drive = if reuse {
            None
        } else {
            let mut animator = ModelAnimator::with_package(data.rig.clone(), data.package.clone());
            if !animator.play(index) {
                return Err(unreadable());
            }
            if animator.mapped_node_count() == 0 {
                return Err(AppError::invalid("The animation skeleton has no bones in common with this model"));
            }
            Some(Drive::new(&self.bones, animator, target.meshes.clone(), &data.parts)?)
        };
        Ok(Some(Prepared { target: target.clone(), data, index, drive }))
    }

    pub fn start(&self, item: Prepared, hold: bool, ticket: &Ticket) -> Result<bool> {
        let Prepared { target, data, index, drive } = item;
        let queue = self.queue.lock();
        if !self.pending(&queue, ticket, target.id)? {
            return Ok(false);
        }
        let mut active = self.active.lock();
        if let Some(mut drive) = drive {
            active.remove(&target.id);
            drive.animator.set_playing(!hold && drive.animator.duration() > 0.);
            drive.bind();
            active.insert(target.id, Active { target: Arc::downgrade(&target), data, drive, last: Instant::now() });
        } else {
            let Some(item) = active.get_mut(&target.id).filter(|item| Arc::ptr_eq(&item.data, &data)) else {
                return Ok(false);
            };
            let animator = &mut item.drive.animator;
            if !animator.play(index) {
                return Err(AppError::invalid("The selected animation is unreadable"));
            }
            animator.set_playing(!hold && animator.duration() > 0.);
            item.last = Instant::now();
            item.drive.update(0.);
        }
        drop(active);
        drop(queue);
        self.changed();
        Ok(true)
    }

    /// A capture reserves the current pose. An in-flight user request
    /// takes precedence, and later commands invalidate the reservation.
    pub fn reserve(&self, target: u32) -> Option<Ticket> {
        self.queue.lock().reserve(target)
    }

    pub fn current(&self, target: u32, ticket: &Ticket) -> bool {
        self.queue.lock().pending(ticket, target, self.selection_change.load(Ordering::Acquire))
    }

    pub fn stop(&self, target: Option<u32>) {
        let mut queue = self.queue.lock();
        queue.stop(target);
        if let Some(id) = target {
            self.active.lock().remove(&id);
        } else {
            self.active.lock().clear();
        }
        // A failed decode is cached in its package. The next list or play must see repaired binders.
        self.clear_library();
        drop(queue);
        self.changed();
    }

    pub fn attachment(&self, target: &Target, name: &str, value: Option<&Attachment>) -> bool {
        let changed = self.active.lock().get_mut(&target.id).is_some_and(|item| item.drive.attachment(name, value));
        if changed {
            self.changed()
        }
        changed
    }

    pub fn refresh(&self, target: &Target) {
        if let Some(item) = self.active.lock().get_mut(&target.id) {
            item.drive.publish();
        }
        self.changed();
    }

    fn changed(&self) {
        self.revision.fetch_add(1, Ordering::Release);
        self.viewport.changed();
    }
}
