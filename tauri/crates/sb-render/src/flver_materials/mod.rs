//! The materials of models: which shader draws them, with which textures, and the record that the shader reads.
//!
//! A [`FlverMaterial`] is made of what a FLVER says about a material (a [`MaterialSource`]) and of the MTD or MATBIN that it names
//! (a [`MaterialDefinition`]). It needs no graphics card. [`LoadedMaterial`] is one whose textures are being loaded and whose
//! record is on the card.
//!
//! See `docs/formats/renderer-flver-materials.md`.

mod build;
mod deform;
mod loaded;
mod record;
mod shading;
mod textures;

use std::collections::BTreeMap;
use std::sync::Arc;

use sb_contract::ProjectType;
use sb_resources::material_definitions::{Blending, Customize, MaterialDefinition};
use sb_settings::ViewportSettings;

use crate::flver_geometry::{MeshNeeds, VertexFormat};
use crate::gpu_core::Constants;
use crate::scene_pipeline::RenderProfile;

pub use loaded::LoadedMaterial;
pub use record::{TextureIndex, ENTRY_SIZE};
pub use shading::{CustomizeValues, MakeupValues};
use textures::Bound;

/// What a FLVER says about one of its materials
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MaterialSource<'a> {
    /// Its own name, such as `#11#Hair01`
    pub name: Option<&'a str>,
    /// The path of its MTD or MATBIN
    pub mtd: &'a str,
    pub textures: Vec<SourceTexture<'a>>,
    /// The first number of its GX item `GX01`: how far the mask of a blend moves the transition
    pub blend_mask_intensity: Option<f32>,
}

/// A texture of a [`MaterialSource`]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SourceTexture<'a> {
    /// What it is for: the type of a sampler of the MTD or MATBIN
    pub r#type: Option<&'a str>,
    /// Often empty, as the material has the path
    pub path: &'a str,
    pub scale: [f32; 2],
}

/// What a material depends on besides its files
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MaterialOptions {
    pub profile: RenderProfile,
    /// Without textures a model is drawn in one colour, and its materials ask for none
    pub has_textures: bool,
    /// `Viewport_Map_Lightmaps`
    pub has_lightmaps: bool,
    /// The scale of the packed UVs: [`uv_scale`](crate::flver_geometry::uv_scale)
    pub uv_scale: f32,
    /// See [`fading_materials`](crate::flver_geometry::fading_materials)
    pub fades: bool,
    /// Lit as a character: [`is_character_model`]
    pub is_character: bool,
}

impl MaterialOptions {
    pub fn new(game: ProjectType, settings: &ViewportSettings) -> Self {
        Self {
            profile: RenderProfile::of(game),
            has_textures: settings.Viewport_Enable_Texturing,
            has_lightmaps: settings.Viewport_Map_Lightmaps,
            uv_scale: 2048.0,
            fades: false,
            is_character: false,
        }
    }
}

/// A place of a material that a texture can be in. Layers and the like are numbered from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MaterialTexture {
    Albedo(u8),
    Normal(u8),
    /// Or its metallic map
    Specular(u8),
    Shininess(u8),
    /// Or the first texture of an opacity
    BlendMask,
    Emissive,
    Lightmap,
    /// Or the second texture of an opacity
    DetailMask,
    /// Of the layer above the one with this number
    LayerDetailMask(u8),
    DetailAlbedo,
    DetailNormal,
    /// Of the details above the first, or with [`STACK_BACK`](Self::STACK_BACK) of the back faces
    StackAlbedo(u8),
    StackNormal(u8),
    StackWeight,
    Magma,
    /// The animation of the vertices
    VatPosition,
    VatNormal,
    /// Where a character's colour is
    CustomizeMask,
    /// The face that the FaceGen Editor draws. Nothing in the material names it.
    Face,
    /// The stubble of a skin, the body of a face, the cloth of an eye patch or the height of an iris
    CustomizeSecond,
    MakeupMask(u8),
    /// Of the face's, so nothing in the material names it
    Decal,
    DecalMask,
    Burn,
    BurnNormal,
    PaintMask,
    PaintCamo,
    PaintBase,
    PaintBaseNormal,
    PaintLayerAlbedo(u8),
    PaintLayerNormal(u8),
    /// Of an energy effect: edge, core, distortion, flow, mask, extra, and the noise it swells by
    Laser(u8),
}

impl MaterialTexture {
    pub const STACK_BACK: u8 = 4;
}

/// The variants of the shader that differ in what they read of a vertex
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FlverShader {
    /// One colour, without textures
    Simple,
    Standard,
    /// Layers by the vertex alpha, or one layer with something else on the second UV set
    Blend,
    /// Layers by a mask
    BlendMask,
    BlendUv3,
    BlendMaskUv3,
    /// Moves its vertices, or weighs its layers by a recipe
    Deform,
    DeformBlend,
}

impl FlverShader {
    pub fn vertex_format(self) -> VertexFormat {
        match self {
            Self::Simple => VertexFormat::Sky,
            Self::Standard => VertexFormat::Standard,
            Self::Blend | Self::BlendMask => VertexFormat::Uv2,
            Self::BlendUv3 | Self::BlendMaskUv3 => VertexFormat::Uv3,
            Self::Deform | Self::DeformBlend => VertexFormat::Deform,
        }
    }
}

/// A material of a model, as it is drawn
#[derive(Debug, Clone, PartialEq)]
pub struct FlverMaterial {
    /// The short name of its MTD or MATBIN
    pub name: String,
    /// Its own name in the model, which cutscenes name it by
    pub own_name: Option<String>,
    /// `None` if the project has no such MTD or MATBIN
    pub definition: Option<Arc<MaterialDefinition>>,
    /// The part of the model that it belongs to: 11 for `#11#Hair01`
    pub mask: Option<u8>,
    /// Elden Ring's bodies have hair as meshes of its own with the mask of the skin
    pub is_body_hair: bool,
    /// Its files are named as those of models that are for far away
    pub has_low_detail_name: bool,
    /// All of its textures are only there to fill places. The C# doesn't draw such meshes in maps.
    pub has_only_placeholders: bool,

    pub shader: FlverShader,
    /// For the `override`s of the shader, but for 50, which says that the normals of a mesh have a node
    /// ([`has_node_in_normal`](crate::flver_geometry::MeshGeometry::has_node_in_normal))
    pub constants: Constants,
    pub blending: Blending,
    pub depth_write: bool,
    /// It lies on another surface, so it is drawn a little nearer
    pub is_decal: bool,
    /// What it needs of the vertices
    pub needs: MeshNeeds,

    /// RGB multiplies the albedo. Below alpha a pixel is left out.
    pub diffuse: [f32; 4],
    /// The colours of a character, which can be changed: a [`Customize`]
    pub customize: Option<CustomizeValues>,
    /// How far through its animation a material is that a cutscene moves the vertices of, from 0 to 1
    pub animation_time: f32,

    emissive_color: [f32; 4],
    /// Of each layer, with flags above it
    uv_sets: [u16; 4],
    /// What is added to the metallic of each layer, if the material is shaded as metal
    metallic_offsets: Option<[f32; 4]>,
    /// The layers that are white until they have a texture, as their colour comes from elsewhere
    is_white: [bool; 4],
    /// Two textures and the vertex alpha multiply the opacity
    is_opacity_blend: bool,
    /// See [`MaterialSource::blend_mask_intensity`], for a mask that is weighed as the game does it
    mask_blend_intensity: Option<f32>,
    /// It has the entries of blended layers only for the tiling of its mask
    has_mask_entries: bool,
    pub(crate) uses_lightmap: bool,
    places: BTreeMap<MaterialTexture, Bound>,
}

impl FlverMaterial {
    /// The base layer takes its colour from the material, using white in
    /// place of an albedo map. FaceGen scales this against the slot colour.
    pub fn albedo_from_color(&self) -> bool {
        self.is_white[0]
    }

    /// The textures it needs, by their names in a [`Pool`](crate::resources::Pool)
    pub fn textures(&self) -> impl Iterator<Item = (MaterialTexture, &str)> {
        self.places.iter().filter_map(|(place, bound)| {
            let name = bound.name.as_deref().filter(|name| !name.is_empty())?;
            Some((*place, name))
        })
    }

    /// Whether anything of it can glow, once the emissive texture is there
    pub fn may_glow(&self) -> bool {
        let has_emissive = self.textures().any(|(place, _)| place == MaterialTexture::Emissive);
        has_emissive || self.definition().is_some_and(|definition| definition.magma.is_some())
    }

    /// Whether a lightmap of the map belongs on it
    pub fn uses_lightmap(&self) -> bool {
        self.uses_lightmap
    }

    fn definition(&self) -> Option<&MaterialDefinition> {
        self.definition.as_deref()
    }
}

/// Whether a model belongs to a character: `c1234`, or a part in the folder of parts. Characters that are made of parts are drawn
/// as those.
pub fn is_character_model<'a>(name: &str, paths: impl IntoIterator<Item = &'a str>) -> bool {
    let name = name.as_bytes();
    let is_character =
        name.len() >= 5 && name[0].eq_ignore_ascii_case(&b'c') && name[1..5].iter().all(u8::is_ascii_digit);
    is_character
        || paths.into_iter().any(|path| {
            let path = path.replace('\\', "/").to_ascii_lowercase();
            path.contains(".partsbnd") || path.trim_start_matches('/').starts_with("parts/")
        })
}

/// How a character's colour gets on the material. Not on one that is drawn in another way too, which has the place in its
/// record for something else.
pub fn customize_mode(definition: Option<&MaterialDefinition>) -> Customize {
    let is_plain = |d: &&MaterialDefinition| {
        !has_deformer(d)
            && d.blend.is_none()
            && d.detail.is_none()
            && d.magma.is_none()
            && d.water.is_none()
            && d.fur.is_none()
    };
    let slots = definition.filter(is_plain).and_then(|definition| definition.slots.as_ref());
    slots.map_or(Customize::None, |slots| slots.customize)
}

/// Whether it is drawn as one of the paint materials of Armored Core VI
fn is_paint(definition: &MaterialDefinition) -> bool {
    definition.paint.is_some()
        && !has_deformer(definition)
        && definition.magma.is_none()
        && definition.water.is_none()
        && definition.fur.is_none()
        && customize_mode(Some(definition)) == Customize::None
}

fn has_deformer(definition: &MaterialDefinition) -> bool {
    definition.deformer != sb_resources::material_definitions::Deformer::None
}

/// How the specular maps of Dark Souls: Remastered are read. 0: as in other games. 1: RGB is the specular colour and A the
/// roughness. 2: R is the roughness, G the metallic, B the reflectance and A the occlusion.
fn dsr_specular(definition: Option<&MaterialDefinition>, has_gloss_in_specular: bool) -> u32 {
    match definition.filter(|definition| has_gloss_in_specular && definition.frpg_shader()) {
        Some(definition) if definition.material_workflow == 1 => 1,
        Some(_) => 2,
        None => 0,
    }
}
