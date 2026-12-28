use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock, Weak};
use std::time::Instant;

use parking_lot::Mutex;
use sb_contract::event::{ViewportChange, ViewportChanged};
use sb_contract::{Event, Host};
use sb_settings::{Settings, ViewportSettings};
use sb_viewport::{SettingsChange, Transform, ViewportCamera};

use super::ViewportOptions;
use crate::presenter::{Change, ViewportId, Viewports};
use crate::resources::{ProgressWatch, Resources};
use crate::scene_pipeline::{FrameLook, FrameTimes};

/// A final camera update after the owning editor handles input. Recording observes the final pose,
/// while playback can supply its own. Request another frame with `Change::Moving`.
pub type CameraHook = dyn Fn(Instant, &mut ViewportCamera, &ViewportSettings) -> Change + Send + Sync;

type Order = Box<dyn FnOnce(&mut CameraOrder) + Send>;

/// The way to a viewport from any thread. It doesn't keep the viewport open.
#[derive(Clone)]
pub struct ViewportHandle {
    shared: Arc<Shared>,
}

struct Shared {
    viewports: Weak<Viewports>,
    viewport: OnceLock<ViewportId>,
    options: ViewportOptions,
    orders: Mutex<Vec<Order>>,
    hooks: Mutex<BTreeMap<String, Arc<CameraHook>>>,
    camera: Mutex<ViewportCamera>,
    drawn: Mutex<DrawnFrame>,
    probe: OnceLock<crate::scene_pipeline::Probe>,
    resources: Mutex<Option<Loader>>,
}

struct Loader {
    resources: Weak<Resources>,
    _watch: ProgressWatch,
}

pub type SettingsEdit = Box<dyn FnOnce(&mut Settings)>;

/// For the numbers over the picture
#[derive(Debug, Clone, Default)]
pub struct DrawnFrame {
    pub depth: crate::scene_pipeline::DepthStatus,
    pub times: FrameTimes,
    pub look: FrameLook,
    /// The names of the effects over the whole picture
    pub effects: Vec<&'static str>,
    /// Bytes of vertices and of indices on the graphics card, for all viewports
    pub geometry: (u64, u64),
}

/// A [`ViewportHandle`] for what outlives the viewport
pub(super) struct WeakHandle(Weak<Shared>);

impl WeakHandle {
    pub fn upgrade(&self) -> Option<ViewportHandle> {
        self.0.upgrade().map(|shared| ViewportHandle { shared })
    }
}

/// What a command does with the camera of a viewport
pub struct CameraOrder<'a> {
    pub camera: &'a mut ViewportCamera,
    pub settings: &'a ViewportSettings,
    /// What [`ViewportCamera`] says to change in the settings, which the viewport saves
    pub change: SettingsChange,
    /// Changes other settings, after the order
    pub edit: Option<SettingsEdit>,
    /// Asks the editor for the [place of its selection](super::ViewportOwner::selection)
    pub selection: &'a mut dyn FnMut() -> Option<Transform>,
}

impl ViewportHandle {
    pub(super) fn new(viewports: &Arc<Viewports>, options: ViewportOptions, camera: ViewportCamera) -> Self {
        Self {
            shared: Arc::new(Shared {
                viewports: Arc::downgrade(viewports),
                viewport: OnceLock::new(),
                options,
                orders: Mutex::default(),
                hooks: Mutex::default(),
                camera: Mutex::new(camera),
                drawn: Mutex::default(),
                probe: OnceLock::new(),
                resources: Mutex::default(),
            }),
        }
    }

    pub(super) fn connect(&self, id: ViewportId) {
        let _ = self.shared.viewport.set(id);
        // For what was asked before
        self.changed();
    }

    /// `None` while it is being opened
    pub fn id(&self) -> Option<ViewportId> {
        self.shared.viewport.get().copied()
    }

    pub fn options(&self) -> ViewportOptions {
        self.shared.options
    }

    pub(super) fn observe_exposure(&self, probe: crate::scene_pipeline::Probe) {
        let _ = self.shared.probe.set(probe);
    }

    /// The last exposure measured by the live viewport. A snapshot never replaces it.
    pub fn exposure(&self) -> Option<crate::scene_pipeline::ExposureReading> {
        self.shared.probe.get()?.reading()
    }

    /// Whether it still draws. It doesn't after it was closed, or when its graphics card was lost.
    pub fn is_open(&self) -> bool {
        let found = self.shared.viewports.upgrade().zip(self.id());
        found.is_some_and(|(viewports, id)| viewports.is_open(id))
    }

    /// Makes the viewport look for changes. Those of its [scene](super::Stage::changes) do that themselves.
    pub fn changed(&self) {
        if let Some((viewports, id)) = self.shared.viewports.upgrade().zip(self.id()) {
            viewports.changed(id);
        }
    }

    /// Register or remove a named camera callback. Do not hold a strong reference to this handle
    /// in the callback. A change wakes the renderer even if it was stationary.
    pub fn set_camera_hook(&self, name: &str, hook: Option<Arc<CameraHook>>) {
        if let Some(hook) = hook {
            self.shared.hooks.lock().insert(name.to_owned(), hook);
        } else {
            self.shared.hooks.lock().remove(name);
        }
        self.changed();
    }

    pub(super) fn update_camera(
        &self,
        now: Instant,
        camera: &mut ViewportCamera,
        settings: &ViewportSettings,
    ) -> Change {
        let hooks: Vec<_> = self.shared.hooks.lock().values().cloned().collect();
        let mut change = Change::None;
        for hook in hooks {
            match hook(now, camera, settings) {
                Change::None => {}
                Change::Still if change == Change::Moving => {}
                next => change = next,
            }
        }
        change
    }

    /// Has the camera changed before the next picture, such as to frame the selection. C#: `FrameBox` and the others of
    /// `IViewport`.
    pub fn move_camera(&self, order: impl FnOnce(&mut CameraOrder) + Send + 'static) {
        self.shared.orders.lock().push(Box::new(order));
        self.changed();
    }

    /// As it was for the last picture
    pub fn camera(&self) -> ViewportCamera {
        self.shared.camera.lock().clone()
    }

    /// About the last picture
    pub fn drawn(&self) -> DrawnFrame {
        self.shared.drawn.lock().clone()
    }

    pub(super) fn show_drawn(&self, drawn: DrawnFrame) {
        *self.shared.drawn.lock() = drawn;
    }

    /// What its editor loads, if it has said so and still has them
    pub fn resources(&self) -> Option<Arc<Resources>> {
        self.shared.resources.lock().as_ref()?.resources.upgrade()
    }

    pub(super) fn show_resources(&self, resources: &Arc<Resources>, watch: ProgressWatch) {
        *self.shared.resources.lock() = Some(Loader { resources: Arc::downgrade(resources), _watch: watch });
    }

    pub(super) fn downgrade(&self) -> WeakHandle {
        WeakHandle(Arc::downgrade(&self.shared))
    }

    /// Tells the page
    pub(super) fn tell(&self, host: &Host, change: ViewportChange) {
        if let Some(ViewportId(viewport)) = self.id() {
            host.emit(Event::ViewportChanged(ViewportChanged { viewport, change }));
        }
    }

    /// The camera as it was before
    pub(super) fn show_camera(&self, camera: &ViewportCamera) -> ViewportCamera {
        std::mem::replace(&mut *self.shared.camera.lock(), camera.clone())
    }

    pub(super) fn take_orders(&self) -> Vec<Order> {
        std::mem::take(&mut self.shared.orders.lock())
    }
}
