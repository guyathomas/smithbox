use super::{CaptureRequest, Captured};
use crate::gpu_core::Gpu;
use crate::presenter::Scene;
use sb_contract::{AppError, Result};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

/// Dropping a pending capture cancels the request, including while the scene is loading.
pub struct PendingCapture<T = Captured> {
    _guard: Arc<()>,
    receive: Receiver<Result<T>>,
}

impl<T> PendingCapture<T> {
    pub fn wait(self) -> Result<T> {
        self.wait_with(|| Ok(()))
    }

    pub fn wait_with(self, check: impl Fn() -> Result<()>) -> Result<T> {
        let deadline = Instant::now() + Duration::from_secs(145);
        loop {
            check()?;
            match self.receive.recv_timeout(Duration::from_millis(100)) {
                Ok(answer) => return answer,
                Err(RecvTimeoutError::Disconnected) => return Err(AppError::not_found("The viewport is closed")),
                Err(RecvTimeoutError::Timeout) if Instant::now() >= deadline => {
                    return Err(AppError::internal("The viewport did not respond to the capture request"))
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }
}

type Complete = Box<dyn FnOnce(&mut dyn Scene, &Gpu, Result<bool>) + Send>;

pub(crate) struct Job {
    pub due: Instant,
    start: Instant,
    since_ready: Option<Instant>,
    quiet: u32,
    pub(crate) requested: Weak<()>,
    quiet_frames: u32,
    picture: Option<Arc<CaptureRequest>>,
    complete: Complete,
}

impl Job {
    pub fn new(request: CaptureRequest) -> (Self, PendingCapture) {
        let request = Arc::new(request);
        Self::request(Some(request.clone()), if request.stable { 20 } else { 0 }, move |scene, gpu, settled| {
            scene.capture(gpu, &request).map(|picture| Captured { settled, ..picture })
        })
    }

    pub fn snap(request: crate::scene_pipeline::SnapDepthRequest) -> (Self, PendingCapture<Vec<Option<f32>>>) {
        Self::request(None, 1, move |scene, _, settled| {
            if !settled {
                return Err(AppError::conflict(
                    "Scene geometry is still loading. Retry snap to floor when it is ready.",
                ));
            }
            scene.snap_depth(&request)
        })
    }

    fn request<T: Send + 'static>(
        picture: Option<Arc<CaptureRequest>>,
        quiet_frames: u32,
        draw: impl FnOnce(&mut dyn Scene, &Gpu, bool) -> Result<T> + Send + 'static,
    ) -> (Self, PendingCapture<T>) {
        let guard = Arc::new(());
        let requested = Arc::downgrade(&guard);
        let (send, receive) = mpsc::channel();
        let now = Instant::now();
        let complete: Complete = Box::new(move |scene, gpu, ready| {
            let _ = send.send(ready.and_then(|settled| draw(scene, gpu, settled)));
        });
        let job =
            Self { due: now, start: now, requested, quiet_frames, picture, complete, since_ready: None, quiet: 0 };
        (job, PendingCapture { _guard: guard, receive })
    }

    /// Between attempts the drawing thread can still draw live frames and respond to user input.
    pub fn step(mut self, scene: &mut dyn Scene, gpu: &Gpu) -> Option<Self> {
        self.requested.upgrade()?;
        let now = Instant::now();
        let ready = scene.capture_ready(self.picture.as_deref());
        let settled = match ready {
            Readiness::Loading if now - self.start > Duration::from_secs(120) => {
                (self.complete)(scene, gpu, Err(AppError::internal("The scene did not finish loading")));
                return None;
            }
            Readiness::Loading => {
                self.quiet = 0;
                self.since_ready = None;
                false
            }
            Readiness::Settling => {
                self.quiet = 0;
                self.since_ready.get_or_insert(now);
                false
            }
            Readiness::Ready => {
                self.since_ready.get_or_insert(now);
                self.quiet += 1;
                self.quiet >= self.quiet_frames
            }
        };
        if !settled
            && (ready == Readiness::Loading || self.quiet_frames != 0)
            && self.since_ready.is_none_or(|start| now - start < Duration::from_secs(20))
        {
            self.due = now + Duration::from_millis(12);
            return Some(self);
        }
        (self.complete)(scene, gpu, Ok(settled));
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readiness {
    /// Editor still assembling the scene.
    Loading,
    /// Editor ready but texture or geometry uploads are active.
    Settling,
    Ready,
}
