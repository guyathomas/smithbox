//! c0000 is commonly just a skeleton. Keep the body and equipment in a separate proxy so the
//! parts follow the same turntable and animation without becoming editable meshes of the FLVER.
use std::sync::Arc;
use std::time::Duration;

use ed_preview::animation::Target;
use ed_preview::composition::{AnimatedPart, Appearance, COMPOSITE_MODEL};
use ed_preview::wardrobe::Clothes;
use sb_contract::{AppError, Result, TaskContext};
use sb_io::Matrix4x4;
use sb_render::mesh_proxies::{MeshLook, MeshProxy};
use sb_settings::{RenderFilter, Settings};
use sb_viewport::BoundingBox;

use super::Scene;

pub(super) struct Character {
    mesh: Arc<MeshProxy>,
    animated: Vec<AnimatedPart>,
    pub count: u32,
}

impl Character {
    pub fn new(
        cx: &TaskContext,
        scene: &Scene,
        settings: &Settings,
        appearance: &Appearance,
        world: Matrix4x4,
    ) -> Result<Option<Self>> {
        if appearance.parts.is_empty() {
            return Ok(None);
        }
        let clothes = Clothes::prepare(cx, appearance)?;
        let look = MeshLook { world, filter: RenderFilter::Meshes, ..Default::default() };
        let textures =
            settings.viewport.Viewport_Enable_Texturing && settings.model_editor.ModelEditor_TextureLoad_Characters;
        let Some(body) = clothes.draw(&scene.assets.resources, &scene.stage.scene, look, COMPOSITE_MODEL, textures)
        else {
            return Ok(None);
        };
        while !body.load.wait(Duration::from_millis(100)) {
            cx.check()?;
            if !scene.stage.viewport.is_open() {
                return Err(AppError::not_found("The model viewport is closed"));
            }
        }
        let mesh = Arc::new(body.proxy);
        let count = (0..clothes.parts.len()).filter(|&source| !mesh.parts(source).is_empty()).count() as u32;
        Ok(Some(Self { mesh, animated: clothes.animated, count }))
    }

    pub fn bind(&self, target: Target) -> Target {
        target.with_parts(&self.mesh, self.animated.clone())
    }
    pub fn turn(&self, world: Matrix4x4) {
        self.mesh.change(|look| look.world = world)
    }
    pub fn bounds(&self) -> Option<BoundingBox> {
        self.mesh.look().visible.then(|| self.mesh.bounds()).flatten()
    }
}
