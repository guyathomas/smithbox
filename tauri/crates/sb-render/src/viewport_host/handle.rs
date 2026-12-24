use std::sync::{Arc, OnceLock, Weak};

use parking_lot::Mutex;
use sb_settings::ViewportSettings;
use sb_viewport::{SettingsChange, ViewportCamera};

use crate::presenter::{ViewportId, Viewports};

type Order = Box<dyn FnOnce(&mut CameraOrder) + Send>;

/// The way to a viewport from any thread. It doesn't keep the viewport open.
#[derive(Clone)]
pub struct ViewportHandle {
    shared: Arc<Shared>,
}

struct Shared {
    viewports: Weak<Viewports>,
    viewport: OnceLock<ViewportId>,
    orders: Mutex<Vec<Order>>,
    camera: Mutex<ViewportCamera>,
}

/// What a command does with the camera of a viewport
pub struct CameraOrder<'a> {
    pub camera: &'a mut ViewportCamera,
    pub settings: &'a ViewportSettings,
    /// What [`ViewportCamera`] says to change in the settings, which the viewport saves
    pub change: SettingsChange,
}

impl ViewportHandle {
    pub(super) fn new(viewports: &Arc<Viewports>, camera: ViewportCamera) -> Self {
        let (orders, camera) = (Mutex::default(), Mutex::new(camera));
        Self {
            shared: Arc::new(Shared {
                viewports: Arc::downgrade(viewports),
                viewport: OnceLock::new(),
                orders,
                camera,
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

    /// As it was for the last picture
    pub fn camera(&self) -> ViewportCamera {
        self.shared.camera.lock().clone()
    }

    pub(super) fn show_camera(&self, camera: &ViewportCamera) {
        let mut shown = self.shared.camera.lock();
        if *shown != *camera {
            shown.clone_from(camera);
        }
    }

    pub(super) fn take_orders(&self) -> Vec<Order> {
        std::mem::take(&mut self.shared.orders.lock())
    }
}
