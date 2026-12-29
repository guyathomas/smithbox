use wgpu::{BindGroup, CommandEncoder, TextureView};

use super::{Frame, FrameLook, SceneTarget, ViewTextures};
use crate::scene_core::{RenderScene, SceneResources, SharedGroups};

/// Something that is drawn or computed around the scene: shadows, the map of the rain, light clusters, fog, or a test
/// against its depth. A [`ScenePipeline`](super::ScenePipeline) calls all of its passes in the order they were added in,
/// at each of these places.
///
/// A pass owns its settings, textures and buffers. It fills those fields of [`SceneParams`](super::SceneParams) that belong
/// to it, which are 0 without it.
pub trait ScenePass: Send {
    /// For messages
    fn name(&self) -> &'static str;

    /// Decides what it does in this frame, fills its lists of draws, and gives the textures it will draw. Nothing is sent to
    /// the graphics card yet.
    fn prepare(&mut self, _frame: &mut Frame, _scene: &RenderScene, _textures: &mut ViewTextures) {}

    /// Before the scene is drawn, for all that it reads. The group of the view can't be used in a pass that draws one of its
    /// textures: make a [`ViewGroup`](super::ViewGroup) for that.
    fn before_scene(&mut self, _draw: &mut SceneDraw) {}

    /// After what is opaque, whose depth was copied, and before what is transparent. It can draw into the target.
    fn after_opaque(&mut self, _draw: &mut SceneDraw) {}

    /// After all of the scene, before the effects over the whole picture
    fn after_scene(&mut self, _draw: &mut SceneDraw) {}

    /// Adds what it does in this frame. Called after [`prepare`](Self::prepare).
    fn report(&self, _frame: &Frame, _look: &mut FrameLook) {}
}

/// What a pass draws with
pub struct SceneDraw<'a, 'f> {
    pub encoder: &'a mut CommandEncoder,
    pub resources: &'a SceneResources,
    pub groups: &'a SharedGroups,
    /// Group 0
    pub view: &'a BindGroup,
    pub frame: &'a Frame<'f>,
    pub target: &'a SceneTarget,
}

/// What a [`PostPass`] does to the picture
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostKind {
    /// Draws all of it anew
    Rewrites,
    /// Only adds light. If nothing after it rewrites the picture, that is left to the end, which saves a whole step.
    Adds,
    /// Only looks at it
    Measures,
}

/// An effect over the whole picture, between the scene and the colours on the screen
pub trait PostPass: Send {
    /// For messages and the settings
    fn name(&self) -> &'static str;

    fn kind(&self) -> PostKind {
        PostKind::Rewrites
    }

    /// It shows something in place of the picture, so that it also runs where the effects are off, as in Editor mode
    fn is_debug_view(&self) -> bool {
        false
    }

    /// In each frame before anything else, whether it is active or not
    fn begin_frame(&mut self) {}

    fn is_active(&self, frame: &Frame) -> bool;

    /// Whether the picture has to be moved by a part of a pixel in each frame, for one that is active
    fn needs_jitter(&self) -> bool {
        false
    }

    /// Reserve intermediate textures before switching the chain to its new destination.
    /// A pass that cannot allocate them leaves the previous picture intact.
    fn prepare(&mut self, _resources: &SceneResources, _frame: &Frame) -> bool {
        true
    }

    /// Writes to all of the destination. Without one there is nothing to write: one that [measures](PostKind::Measures)
    /// never has one, and one that [adds](PostKind::Adds) then gives what is to be added.
    fn run(&mut self, draw: &mut PostDraw) -> Option<Addition>;
}

pub struct PostDraw<'a, 'f> {
    pub encoder: &'a mut CommandEncoder,
    pub resources: &'a SceneResources,
    pub frame: &'a Frame<'f>,
    pub target: &'a SceneTarget,
    /// Linear light: the scene, or what the pass before made of it
    pub source: &'a TextureView,
    /// [`POST_FORMAT`](super::POST_FORMAT), as large as the scene
    pub destination: Option<&'a TextureView>,
}

/// Light that is added at the end. The texture can be smaller than the picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Addition {
    pub texture: TextureView,
    pub scale: f32,
}
