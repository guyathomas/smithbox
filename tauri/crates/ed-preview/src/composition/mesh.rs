use std::sync::Arc;

use sb_contract::ProjectType;
use sb_io::numerics::Matrix4x4;
use sb_project::locators::{models, ResourceDescriptor};
use sb_project::vfs::VfsPath;
use sb_render::flver_model::ModelResource;
use sb_render::mesh_proxies::{MeshLook, MeshProxy, MeshScene, MeshSource, ModelFilter};
use sb_render::resources::{Kind, Kinds, Load, LoadOptions, Resources};

use super::appearance::{Appearance, CharacterPart};
use super::character::Characters;
use super::weapon::Attachment;

/// The model of a part, and how it is seen on the character.
#[derive(Debug, Clone, PartialEq)]
pub struct PartModel {
    pub source: PartSource,
    pub filter: ModelFilter,
    /// Where it is while the character stands in its reference pose, such as a weapon in a hand.
    pub attach: Matrix4x4,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartSource {
    Part(ResourceDescriptor),
    /// Something else in a binder, which is all loaded. It is found by its name.
    Container {
        name: String,
        file: VfsPath,
    },
}

impl PartSource {
    /// What the model is called once it is loaded.
    pub fn name(&self) -> String {
        match self {
            Self::Part(asset) => asset.name(),
            Self::Container { name, .. } => name.clone(),
        }
    }
}

/// A part of a character that an animation can move.
#[derive(Debug, Clone, PartialEq)]
pub struct AnimatedPart {
    /// Its number among the parts, which is that of its source in the mesh.
    pub source: usize,
    pub name: String,
    /// The file that its model is in.
    pub container: Option<VfsPath>,
    /// For a weapon.
    pub attachment: Option<Attachment>,
}

/// A character in a scene. Its sources are the parts, in their order.
pub struct CharacterMesh {
    pub proxy: MeshProxy,
    /// The models and textures that are on their way.
    pub load: Load,
}

impl Characters<'_> {
    /// The models of a character. `uses_masks` is the setting `Viewport_Enable_Model_Masks`, and `has_materials` whether the
    /// project's material files are loaded.
    pub fn part_models(&self, appearance: &Appearance, uses_masks: bool, has_materials: bool) -> Vec<PartModel> {
        let is_er = self.game() == ProjectType::ER;
        // A part of a face is only the front of a head, and that of the body is the back of it. Without a face there is no head
        let has_face = appearance.parts.iter().any(|part| part.name.starts_with("fg_"));
        let model = |part: &CharacterPart| {
            let is_body = part.name.starts_with("fc_");
            let filter = ModelFilter {
                masks: appearance.masks.clone().filter(|_| uses_masks && part.hand.is_none()),
                // Not of armor, which has fur. With a face, its row says how much hair the body has
                hides_body_hair: is_body && !(has_face && is_er),
                hides_head: is_body && !has_face && is_er,
                hides_face: is_body && is_er,
                // Some models have leftovers that the game can't draw, such as a whole body in hr_a_0100
                hides_undefined: is_er && has_materials,
                only: None,
            };
            let source = match &part.container {
                Some(file) => PartSource::Container { name: part.name.clone(), file: file.clone() },
                None => PartSource::Part(models::part(self.model, &part.name)),
            };
            PartModel { source, filter, attach: self.in_rest_pose(part) }
        };
        appearance.parts.iter().map(model).collect()
    }

    fn in_rest_pose(&self, part: &CharacterPart) -> Matrix4x4 {
        let place = || {
            let held = self.attachment(part)?;
            let rig = &self.body().rig;
            Some(held.offset * rig.nodes()[rig.find_node(&held.node)?].reference_world)
        };
        place().unwrap_or(Matrix4x4::IDENTITY)
    }

    /// Puts a character into a scene and loads its models. `None` if it has no parts. `job` is what the load is called in the
    /// progress. See [`part_models`](Self::part_models) for the last two.
    #[allow(clippy::too_many_arguments, reason = "They come from different places")]
    pub fn mesh(
        &self,
        appearance: &Appearance,
        resources: &Resources,
        scene: &Arc<MeshScene>,
        look: MeshLook,
        job: &str,
        uses_masks: bool,
        has_materials: bool,
    ) -> Option<CharacterMesh> {
        let parts = self.part_models(appearance, uses_masks, has_materials);
        CharacterMesh::from_parts(resources, scene, look, job, &parts)
    }

    /// The parts that an animation of the character moves. What is in a binder of its own isn't.
    pub fn animated_parts(&self, appearance: &Appearance) -> Vec<AnimatedPart> {
        let parts = appearance.parts.iter().enumerate().filter(|(_, part)| part.container.is_none());
        let animated = parts.map(|(source, part)| AnimatedPart {
            source,
            name: part.name.clone(),
            container: models::part(self.model, &part.name).container(self.model),
            attachment: self.attachment(part),
        });
        animated.collect()
    }
}

impl CharacterMesh {
    /// A task can resolve the parts under the project lock and start the actual loads afterwards.
    pub fn from_parts(
        resources: &Resources,
        scene: &Arc<MeshScene>,
        look: MeshLook,
        job: &str,
        parts: &[PartModel],
    ) -> Option<Self> {
        if parts.is_empty() {
            return None;
        }
        let pool = resources.default_pool();
        let sources: Vec<_> =
            parts.iter().map(|part| MeshSource::resource(&pool.find::<ModelResource>(&part.source.name()))).collect();
        let proxy = MeshProxy::new(scene, sources, look);
        for (number, part) in parts.iter().enumerate() {
            proxy.change_source(number, |look| {
                look.filter = part.filter.clone();
                look.attach = part.attach;
            });
        }
        let options = LoadOptions {
            kinds: Kinds::of(Kind::Model) | Kinds::of(Kind::Texture),
            job: Some(job.to_owned()),
            ..LoadOptions::default()
        };
        let load = Load::all(parts.iter().map(|part| match &part.source {
            PartSource::Part(asset) => pool.load_asset::<ModelResource>(asset, &options),
            PartSource::Container { file, .. } => pool.load_container(file, &options),
        }));
        // So that the uploads are spread over the frames, as those of a map are
        resources.track(job, &load);
        Some(CharacterMesh { proxy, load })
    }
}
