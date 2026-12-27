//! Pictures of what a viewport shows, in any size. C#: `ViewportCapture`, `ViewportSnapshot` and `MaterialOracleCapture`.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use sb_settings::{RenderFilter, ViewportSettings};
use sb_viewport::{CameraView, ViewportCamera, ViewportRect};
use wgpu::Texture;

use super::{SharedClock, Stage, ViewportOwner};
use crate::gizmos_grids::GRIDS;
use crate::post_tonemap::ExposureWatch;
use crate::previews::{Picture, SceneImages};
use crate::scene_core::RenderScene;
use crate::scene_pipeline::{Features, ScenePipeline};

/// How often in a row nothing may be missing any more. Textures can still come after the meshes.
const CALM_FRAMES: u32 = 4;
/// The same if edges are smoothed over time, which takes this many pictures
const SMOOTH_FRAMES: u32 = 20;
/// In stops
const EXPOSURE_TOLERANCE: f32 = 0.02;
/// Between two looks at whether all is there
const PAUSE: Duration = Duration::from_millis(16);

/// What is over a map or model for the one who edits it, and not a part of it
const HELPERS: [RenderFilter; 13] = [
    RenderFilter::Debug,
    RenderFilter::Editor,
    RenderFilter::Collision,
    RenderFilter::Navmesh,
    RenderFilter::Region,
    RenderFilter::Light,
    RenderFilter::AutoInvade,
    RenderFilter::Dummies,
    RenderFilter::Nodes,
    RenderFilter::LightProbe,
    RenderFilter::ConnectCollision,
    RenderFilter::ObjectCollision,
    GRIDS,
];

type PlaceCamera = Box<dyn FnOnce(&mut ViewportCamera, &ViewportSettings) + Send>;

/// What picture to take. The handles are never on it.
pub struct CaptureRequest {
    pub size: [u32; 2],
    /// Moves a copy of the viewport's camera. That of the viewport stays where it is.
    pub camera: Option<PlaceCamera>,
    /// Without grids, collision, regions and the like
    pub hides_helpers: bool,
    /// Without smoothing over time, so that the same scene gives the same picture
    pub is_stable: bool,
    /// Also gives the numbers of the scene before the effects
    pub images: bool,
    /// How long it waits for what is loaded, and for the exposure. The picture is taken then in any case.
    pub longest: Duration,
}

impl Default for CaptureRequest {
    fn default() -> Self {
        Self {
            size: [768, 512],
            camera: None,
            hides_helpers: true,
            is_stable: true,
            images: false,
            longest: Duration::from_secs(20),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Capture {
    pub picture: Picture,
    pub images: Option<SceneImages>,
    /// Whether all was there, and the exposure stood still
    pub is_settled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CaptureError {
    #[error("the viewport was closed")]
    Closed,
    #[error("the picture can't be taken: {0}")]
    Card(String),
}

type Then = Box<dyn FnOnce(Result<Capture, CaptureError>) + Send>;

/// Always answers, also if it is only dropped
pub(super) struct Order {
    request: CaptureRequest,
    then: Option<Then>,
}

impl Order {
    pub fn new(request: CaptureRequest, then: Then) -> Self {
        Self { request, then: Some(then) }
    }

    fn answer(mut self, result: Result<Capture, CaptureError>) {
        if let Some(then) = self.then.take() {
            then(result);
        }
    }
}

impl Drop for Order {
    fn drop(&mut self) {
        if let Some(then) = self.then.take() {
            then(Err(CaptureError::Closed));
        }
    }
}

/// The pictures that a viewport is to take, one after another. Each is drawn beside what the page sees, with a camera and effects of
/// its own, so nothing of the viewport has to be put back.
#[derive(Default)]
pub(super) struct Captures {
    waiting: VecDeque<Order>,
    current: Option<Current>,
}

struct Current {
    order: Order,
    pipeline: ScenePipeline,
    exposure: ExposureWatch,
    target: Texture,
    view: CameraView,
    focus_distance: f32,
    settings: ViewportSettings,
    begun: Instant,
    /// How many pictures in a row had everything
    calm: u32,
}

/// What of the viewport is drawn
pub(super) struct Shown<'a, O> {
    pub stage: &'a Stage,
    pub owner: &'a mut O,
    pub scene: &'a mut RenderScene,
    pub settings: &'a ViewportSettings,
    pub camera: &'a ViewportCamera,
    /// Something isn't loaded or made yet
    pub is_loading: bool,
}

impl Captures {
    pub fn add(&mut self, orders: Vec<Order>) {
        self.waiting.extend(orders);
    }

    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty() && self.current.is_none()
    }

    /// Draws the current one, and gives it away if it is good. Then it says when to be called again.
    pub fn work<O: ViewportOwner>(&mut self, mut shown: Shown<O>) -> Option<Duration> {
        if self.current.is_none() {
            let order = self.waiting.pop_front()?;
            match Current::new(order, &mut shown) {
                Ok(current) => self.current = Some(current),
                Err((order, error)) => order.answer(Err(error)),
            }
        }
        if let Some(mut current) = self.current.take() {
            match current.draw(&mut shown) {
                Ok(false) => {
                    self.current = Some(current);
                    return Some(PAUSE);
                }
                Ok(true) => {
                    let result = current.take(&shown);
                    current.order.answer(result);
                }
                Err(error) => current.order.answer(Err(error)),
            }
        }
        (!self.is_empty()).then_some(Duration::ZERO)
    }
}

impl Current {
    fn new<O: ViewportOwner>(mut order: Order, shown: &mut Shown<O>) -> Result<Self, (Order, CaptureError)> {
        let card = &shown.stage.card;
        let longest = card.gpu.device.limits().max_texture_dimension_2d;
        let size = order.request.size.map(|length| length.clamp(1, longest));
        let mut settings = shown.settings.clone();
        if order.request.is_stable {
            settings.Viewport_Post_Taa = false;
        }
        let mut camera = shown.camera.clone();
        camera.rect = ViewportRect::new(0, 0, size[0] as i32, size[1] as i32);
        if let Some(place) = order.request.camera.take() {
            place(&mut camera, &settings);
        }
        let made = super::host::new_pipeline(shown.stage, shown.owner).map_err(|error| error.to_string());
        let target = Picture::target(&card.gpu, size).ok_or_else(|| "there is no memory for it".to_owned());
        let ((mut pipeline, exposure), target) = match made.and_then(|made| Ok((made, target?))) {
            Ok(made) => made,
            Err(error) => return Err((order, CaptureError::Card(error))),
        };
        pipeline.leave_out_overlay();
        Ok(Self {
            pipeline,
            exposure,
            target,
            view: camera.view(&settings),
            focus_distance: camera.focus_distance,
            settings,
            order,
            begun: Instant::now(),
            calm: 0,
        })
    }

    /// Whether the picture can be taken
    fn draw<O: ViewportOwner>(&mut self, shown: &mut Shown<O>) -> Result<bool, CaptureError> {
        let (game, is_map_editor) = (shown.stage.options.game, shown.stage.options.editor == "map");
        let is_game = Features::new(&self.settings, game, is_map_editor).is_game;
        let clock = shown.stage.host.shared.get::<SharedClock>();
        let time = clock.0.lock().time(Instant::now(), &self.settings, is_game);
        let around = shown.owner.surroundings();
        let input = around.input(self.view, self.focus_distance, &self.settings, game, is_map_editor, time);

        let filter = shown.scene.filter;
        if self.order.request.hides_helpers {
            HELPERS.into_iter().for_each(|kind| shown.scene.show(kind, false));
        }
        let is_drawn = self.pipeline.draw(shown.scene, &input, &self.target.create_view(&Default::default()));
        shown.scene.filter = filter;
        if !is_drawn {
            return Err(CaptureError::Card("there is no memory for it".to_owned()));
        }

        self.calm = if shown.is_loading { 0 } else { self.calm + 1 };
        Ok(self.is_settled() || self.begun.elapsed() > self.order.request.longest)
    }

    fn is_settled(&self) -> bool {
        let stands = self.exposure.get().is_none_or(|state| (state.ev - state.target).abs() < EXPOSURE_TOLERANCE);
        let frames = if self.settings.Viewport_Post_Taa { SMOOTH_FRAMES } else { CALM_FRAMES };
        self.calm >= frames && stands
    }

    fn take<O>(&self, shown: &Shown<O>) -> Result<Capture, CaptureError> {
        let gpu = &shown.stage.card.gpu;
        let failed = |error: crate::gpu_core::ReadError| CaptureError::Card(error.to_string());
        let target = self.pipeline.target().filter(|_| self.order.request.images);
        Ok(Capture {
            picture: Picture::read(gpu, &self.target).map_err(failed)?,
            images: target.map(|target| SceneImages::read(gpu, target)).transpose().map_err(failed)?,
            is_settled: self.is_settled(),
        })
    }
}
