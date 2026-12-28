use std::sync::{Arc, OnceLock, Weak};

use parking_lot::Mutex;
use sb_contract::event::{ViewportChange, ViewportChanged};
use sb_contract::{Event, Host};
use sb_settings::{Settings, ViewportSettings};
use sb_viewport::{SettingsChange, Transform, ViewportCamera};

use super::{capture, Capture, CaptureError, CaptureRequest, ViewportOptions};
use crate::post_tonemap::ExposureWatch;
use crate::presenter::{ViewportId, Viewports};
use crate::resources::Resources;
use crate::scene_pipeline::{FrameLook, FrameTimes};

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
    captures: Mutex<Vec<capture::Order>>,
    camera: Mutex<ViewportCamera>,
    drawn: Mutex<DrawnFrame>,
    resources: Mutex<Weak<Resources>>,
}

pub type SettingsEdit = Box<dyn FnOnce(&mut Settings)>;

/// For the numbers over the picture
#[derive(Debug, Clone, Default)]
pub struct DrawnFrame {
    pub times: FrameTimes,
    pub look: FrameLook,
    /// The names of the effects over the whole picture
    pub effects: Vec<&'static str>,
    /// Of the auto exposure. What it measures comes a little after the picture.
    pub exposure: ExposureWatch,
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
                captures: Mutex::default(),
                camera: Mutex::new(camera),
                drawn: Mutex::default(),
                resources: Mutex::default(),
            }),
        }
    }

    pub(super) fn connect(&self, id: ViewportId) {
        let _ = self.shared.viewport.set(id);
        // For what was asked before
        self.changed();
        self.work();
    }

    /// `None` while it is being opened
    pub fn id(&self) -> Option<ViewportId> {
        self.shared.viewport.get().copied()
    }

    pub fn options(&self) -> ViewportOptions {
        self.shared.options
    }

    /// Whether it still draws. It doesn't after it was closed, or when its graphics card was lost.
    pub fn is_open(&self) -> bool {
        let found = self.shared.viewports.upgrade().zip(self.id());
        found.and_then(|(viewports, id)| viewports.get(id)).is_some_and(|viewport| viewport.is_open())
    }

    /// Makes the viewport look for changes. Those of its [scene](super::Stage::changes) do that themselves.
    pub fn changed(&self) {
        if let Some((viewports, id)) = self.shared.viewports.upgrade().zip(self.id()) {
            viewports.changed(id);
        }
    }

    /// Has the camera changed before the next picture, such as to frame the selection. C#: `FrameBox` and the others of
    /// `IViewport`.
    pub fn move_camera(&self, order: impl FnOnce(&mut CameraOrder) + Send + 'static) {
        self.shared.orders.lock().push(Box::new(order));
        self.changed();
    }

    /// Takes a picture of what the viewport shows once all that is being loaded is there, whether a page shows it or not. `then` is
    /// called once, on the thread of the viewport, which waits for it.
    ///
    /// It counts as loaded when [`resources`](Self::resources) have nothing to do. What isn't asked for yet isn't waited for.
    pub fn capture(&self, request: CaptureRequest, then: impl FnOnce(Result<Capture, CaptureError>) + Send + 'static) {
        let order = capture::Order::new(request, Box::new(then));
        if self.id().is_some() && !self.is_open() {
            return drop(order);
        }
        self.shared.captures.lock().push(order);
        self.work();
    }

    fn work(&self) {
        if let Some((viewports, id)) = self.shared.viewports.upgrade().zip(self.id()) {
            viewports.work(id);
        }
    }

    pub(super) fn take_captures(&self) -> Vec<capture::Order> {
        std::mem::take(&mut self.shared.captures.lock())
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
        self.shared.resources.lock().upgrade()
    }

    pub(super) fn show_resources(&self, resources: &Arc<Resources>) {
        *self.shared.resources.lock() = Arc::downgrade(resources);
    }

    pub(super) fn downgrade(&self) -> WeakHandle {
        WeakHandle(Arc::downgrade(&self.shared))
    }

    /// Tells the page of a change that it shows
    pub fn tell(&self, host: &Host, change: ViewportChange) {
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
