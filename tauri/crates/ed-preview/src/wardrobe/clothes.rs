use std::sync::Arc;

use sb_contract::{Result, TaskContext};
use sb_project::locators::ResourceDescriptor;
use sb_render::mesh_proxies::{MeshLook, MeshScene};
use sb_render::resources::{Kind, Kinds, Load, LoadOptions, Resources};
use sb_resources::material_definitions::Definitions;
use sb_settings::Settings;

use crate::composition::{AnimatedPart, Appearance, CharacterFiles, CharacterMesh, Characters, PartModel};

/// Posed models, weapon anchors and texture sources resolved against one project snapshot.
#[derive(Clone)]
pub struct Clothes {
    pub parts: Vec<PartModel>,
    pub animated: Vec<AnimatedPart>,
    pub common: Option<ResourceDescriptor>,
}

impl Clothes {
    pub fn prepare(cx: &TaskContext, appearance: &Appearance) -> Result<Self> {
        if appearance.parts.iter().any(|part| part.hand.is_some()) {
            CharacterFiles::prepare_body(cx)?;
        }
        cx.read(|project| {
            let character = Characters::of(project)?;
            let settings = project.shared.get::<Settings>();
            let has_materials =
                project.shared.service::<dyn Definitions>().is_some_and(|service| service.available(project));
            Ok(Self {
                parts: character.part_models(appearance, settings.viewport.Viewport_Enable_Model_Masks, has_materials),
                animated: character.animated_parts(appearance),
                common: character.common_textures(),
            })
        })
    }

    /// Start the loads after releasing the project lock. Each instance gets its own proxy.
    pub fn draw(
        &self,
        resources: &Resources,
        scene: &Arc<MeshScene>,
        look: MeshLook,
        job: &str,
        load_common: bool,
    ) -> Option<CharacterMesh> {
        let mut mesh = CharacterMesh::from_parts(resources, scene, look, job, &self.parts)?;
        if let Some(common) = self.common.as_ref().filter(|_| load_common) {
            let options =
                LoadOptions { kinds: Kinds::of(Kind::Texture), job: Some(job.to_owned()), ..LoadOptions::default() };
            let textures = resources.default_pool().load_assets([common], &options, false);
            mesh.load = Load::all([mesh.load, textures]);
        }
        Some(mesh)
    }
}
