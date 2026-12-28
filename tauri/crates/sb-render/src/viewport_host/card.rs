use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::{AppError, Shared};
use sb_settings::Settings;

use super::selection_box;
use crate::gpu_core::{Gpu, GpuError, GpuOptions, OutOfMemory, ShaderFiles};
use crate::presenter::{self, Viewports};
use crate::scene_core::{ResourcesError, SceneResources, SceneSizes};
use crate::scene_pipeline::{self, ViewLayout};
use crate::{basic_shaders, flver_shaders, lighting};

/// What all viewports of the program draw with
const SHADERS: &[ShaderFiles] = &[
    presenter::SHADERS,
    scene_pipeline::SHADERS,
    lighting::SHADERS,
    basic_shaders::SHADERS,
    flver_shaders::SHADERS,
    crate::fx::SHADERS,
    selection_box::SHADERS,
];

#[derive(Debug, Clone, thiserror::Error)]
pub enum CardError {
    #[error(transparent)]
    Gpu(#[from] GpuError),
    #[error(transparent)]
    Resources(#[from] ResourcesError),
    #[error(transparent)]
    Memory(#[from] OutOfMemory),
}

impl From<CardError> for AppError {
    fn from(error: CardError) -> Self {
        match error {
            CardError::Gpu(_) => Self::unsupported(error.to_string()),
            _ => Self::internal(error.to_string()),
        }
    }
}

/// The graphics card, and what every viewport on it shares
pub struct Card {
    pub gpu: Arc<Gpu>,
    pub resources: Arc<SceneResources>,
    pub layout: Arc<ViewLayout>,
}

impl Card {
    pub fn new(gpu: &Arc<Gpu>, sizes: SceneSizes) -> Result<Arc<Self>, CardError> {
        let resources = SceneResources::new(gpu, sizes, SHADERS)?;
        let layout = Arc::new(ViewLayout::new(&resources)?);
        Ok(Arc::new(Self { gpu: gpu.clone(), resources, layout }))
    }
}

/// Has the card that the program draws with: `shared.get::<Graphics>()`
#[derive(Default)]
pub struct Graphics {
    card: Mutex<Option<Arc<Card>>>,
}

impl Graphics {
    /// Opens the card when it is first asked for, which can take a second.
    ///
    /// A card can be lost, by a driver that crashed or was updated. Its viewports then end, which their pages see. This gives
    /// another one afterwards, on which nothing is loaded: whoever keeps something of a card compares it with
    /// [`Arc::ptr_eq`] and loads it again.
    pub fn card(&self, shared: &Shared) -> Result<Arc<Card>, CardError> {
        // Whoever asks at the same time waits for this one
        let mut kept = self.card.lock();
        if let Some(card) = kept.as_ref().filter(|card| card.gpu.lost().is_none()) {
            return Ok(card.clone());
        }
        // First, so that there is room for the next
        *kept = None;
        let gpu = Gpu::open(GpuOptions::default())?;
        let settings = shared.get::<Settings>();
        gpu.set_wait_after_submit(settings.viewport.Viewport_GPU_Wait_After_Submit);
        let card = Card::new(&gpu, SceneSizes::from_settings(&settings.viewport))?;
        Ok(kept.insert(use_card(shared, card)).clone())
    }

    /// Lets the viewports draw with this one, as a test does that has a card already
    pub fn set(&self, shared: &Shared, card: Arc<Card>) {
        *self.card.lock() = Some(use_card(shared, card));
    }
}

/// A texture that arrives changes the pictures of all who draw with it, and no change of a scene tells them
fn use_card(shared: &Shared, card: Arc<Card>) -> Arc<Card> {
    card.gpu.set_wait_after_submit(shared.get::<Settings>().viewport.Viewport_GPU_Wait_After_Submit);
    let viewports = Arc::downgrade(&shared.get::<Viewports>());
    card.resources.textures.wake_with(move || {
        if let Some(viewports) = viewports.upgrade() {
            viewports.all_changed();
        }
    });
    card
}
