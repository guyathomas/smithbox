//! How a viewport's pictures reach the page, and what the user does there comes back (tauri/docs/architecture/viewport.md).
//!
//! The page asks, and a picture is only drawn when the page can take one and something has changed. While the camera moves
//! pictures are sent as planes, 2.7 times smaller; at rest the last one comes again in full quality.
//!
//! Whoever shows something implements [`Scene`] and opens a viewport with [`Viewports::open`]. Its page side is
//! `ui/src/lib/viewport/canvas`.

mod command;
mod pictures;
pub mod protocol;
mod socket;
mod viewport;

use std::collections::HashMap;
use std::io;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use command::register;
pub use socket::{Hello, SocketAddress};
pub use viewport::{Change, Connection, FramePresenter, MovingQuality, Scene, Viewport};

use crate::gpu_core::{Gpu, PipelineError, Pipelines, ShaderFile};
use pictures::Converter;

/// What a scene draws to. Its bytes are what the screen shows, so the colours are encoded already.
pub const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// The shader files of this package, for [`Shaders::new`](crate::gpu_core::Shaders::new)
pub const SHADERS: &[ShaderFile] = &[("Planes.wgsl", include_str!("shaders/Planes.wgsl"))];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct ViewportId(pub u32);

#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    #[error(transparent)]
    Pipeline(#[from] PipelineError),
    #[error("a viewport can't be opened: {0}")]
    Thread(#[from] io::Error),
}

/// All viewports that are open. There is one for the program: `shared.get::<Viewports>()`.
#[derive(Default)]
pub struct Viewports {
    open: Mutex<HashMap<ViewportId, Arc<Viewport>>>,
    last_id: AtomicU32,
    converter: Mutex<Option<(Arc<Gpu>, Arc<Converter>)>>,
    socket: Mutex<Option<SocketAddress>>,
    asked: Mutex<HashMap<ViewportId, command::Asked>>,
}

impl Viewports {
    /// Opens a viewport. The scene is made on its thread, so that it can be slow to make.
    pub fn open(
        &self,
        gpu: &Arc<Gpu>,
        pipelines: &Pipelines,
        scene: impl FnOnce() -> Box<dyn Scene> + Send + 'static,
    ) -> Result<Arc<Viewport>, OpenError> {
        let converter = self.converter(gpu, pipelines)?;
        let id = ViewportId(self.last_id.fetch_add(1, Relaxed) + 1);
        let viewport = Arc::new(Viewport::open(id, gpu.clone(), converter, scene)?);
        self.open.lock().insert(id, viewport.clone());
        Ok(viewport)
    }

    fn converter(&self, gpu: &Arc<Gpu>, pipelines: &Pipelines) -> Result<Arc<Converter>, PipelineError> {
        let mut kept = self.converter.lock();
        if let Some((made_with, converter)) = &*kept {
            if Arc::ptr_eq(made_with, gpu) {
                return Ok(converter.clone());
            }
        }
        let converter = Arc::new(Converter::new(pipelines)?);
        *kept = Some((gpu.clone(), converter.clone()));
        Ok(converter)
    }

    pub fn get(&self, id: ViewportId) -> Option<Arc<Viewport>> {
        self.open.lock().get(&id).cloned()
    }

    /// Its threads end once nobody else has the viewport
    pub fn close(&self, id: ViewportId) {
        self.asked.lock().remove(&id);
        let closed = self.open.lock().remove(&id);
        drop(closed);
    }

    // These short checks can run with a project locked. Borrow the entry so a concurrent close cannot leave
    // this caller holding the final Arc and joining a worker that needs the same project.
    fn with_viewport<T>(&self, id: ViewportId, check: impl FnOnce(&Viewport) -> T) -> Option<T> {
        self.open.lock().get(&id).map(|viewport| check(viewport))
    }

    pub(crate) fn is_open(&self, id: ViewportId) -> bool {
        self.with_viewport(id, Viewport::is_open).unwrap_or(false)
    }

    /// [`Viewport::changed`] of one of them. What it returns is false if it is closed.
    pub fn changed(&self, id: ViewportId) -> bool {
        self.with_viewport(id, Viewport::changed).is_some()
    }

    /// For what all scenes share, such as the settings and the textures
    pub fn all_changed(&self) {
        self.open.lock().values().for_each(|viewport| viewport.changed());
    }

    /// Where the page connects for pictures. The socket is opened when it is first asked for.
    pub fn socket(self: &Arc<Self>) -> io::Result<SocketAddress> {
        let mut socket = self.socket.lock();
        if let Some(address) = &*socket {
            return Ok(address.clone());
        }
        let address = socket::listen(self)?;
        *socket = Some(address.clone());
        Ok(address)
    }
}
