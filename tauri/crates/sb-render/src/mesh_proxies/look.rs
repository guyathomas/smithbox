use std::sync::Arc;

use sb_io::Matrix4x4;
use sb_settings::RenderFilter;
use sb_viewport::DrawGroups;

use super::MeshPart;
use crate::lighting::LightmapBinding;
use crate::scene_core::SelectableId;

/// Where an object is and how it is drawn. All of its meshes share it.
#[derive(Clone)]
pub struct MeshLook {
    pub world: Matrix4x4,
    /// Draws the object once for each of these, such as grass. Each comes before `world`. There can be fewer than there should be: they
    /// have a pool of their own, and what doesn't fit isn't drawn.
    pub instances: Option<Arc<[Matrix4x4]>>,
    pub visible: bool,
    pub filter: RenderFilter,
    pub groups: Option<Arc<DrawGroups>>,
    /// What a click on it selects
    pub selects: Option<SelectableId>,
    pub selected: bool,
    /// Of a map that is out of focus: grey, with gaps. What is selected looks selected.
    pub out_of_focus: bool,
    /// Only models with textures cast one, and only where they are opaque
    pub casts_shadow: bool,
    pub receives_shadow: bool,
    /// From 0 to 1, on top of what the material says. Below 1 a model is drawn as transparent ones are, and casts no shadow.
    pub opacity: f32,
    /// Multiplies the colour of a model, and its opacity where the material is transparent
    pub tint: Option<[f32; 4]>,
    /// In place of the colour that collision has by its type
    pub collision_color: Option<[f32; 4]>,
    /// Which of the view's lightings lights a model. 0 is the view's own.
    pub lighting_set: u8,
    /// Of a part of a map, for its materials that want one
    pub lightmaps: Option<Arc<LightmapBinding>>,
}

impl Default for MeshLook {
    fn default() -> Self {
        Self {
            world: Matrix4x4::IDENTITY,
            instances: None,
            visible: true,
            filter: RenderFilter::All,
            groups: None,
            selects: None,
            selected: false,
            out_of_focus: false,
            casts_shadow: true,
            receives_shadow: true,
            opacity: 1.0,
            tint: None,
            collision_color: None,
            lighting_set: 0,
            lightmaps: None,
        }
    }
}

impl MeshLook {
    /// A hit filter applies to the whole part. Otherwise each collision layer
    /// can override the color baked into its own shared mesh.
    pub(super) fn collision_tint(&self, source: &SourceLook) -> Option<[f32; 4]> {
        self.collision_color.or_else(|| source.collision_color.map(|color| color.map(|x| f32::from(x) / 255.0)))
    }
}

/// What only one of an object's models has, such as the armor of a character
#[derive(Clone)]
pub struct SourceLook {
    /// Where it is in the object, such as a weapon in a hand. It comes before [`MeshLook::world`].
    pub attach: Matrix4x4,
    pub visible: bool,
    /// The current color of this collision layer, independent of visibility and selection.
    pub collision_color: Option<[u8; 4]>,
    pub filter: ModelFilter,
    /// Moves it. Without one it stands as it was made.
    pub pose: Option<Arc<dyn MeshPose>>,
}

impl Default for SourceLook {
    fn default() -> Self {
        Self {
            attach: Matrix4x4::IDENTITY,
            visible: true,
            collision_color: None,
            filter: ModelFilter::default(),
            pose: None,
        }
    }
}

#[test]
fn collision_colors_keep_each_layer_until_the_hit_filter_overrides_them() {
    let mut look = MeshLook { selected: true, ..Default::default() };
    let low = SourceLook { collision_color: Some([0, 255, 0, 255]), ..Default::default() };
    let high = SourceLook { collision_color: Some([255, 0, 255, 255]), ..Default::default() };
    assert_eq!(look.collision_tint(&SourceLook::default()), None);
    assert_eq!(look.collision_tint(&low), Some([0., 1., 0., 1.]));
    assert_eq!(look.collision_tint(&high), Some([1., 0., 1., 1.]));
    look.collision_color = Some([0.1, 0.2, 0.3, 0.4]);
    assert_eq!(look.collision_tint(&low), look.collision_color);
    assert_eq!(look.collision_tint(&high), look.collision_color);
    look.collision_color = None;
    assert_eq!(look.collision_tint(&high), Some([1., 0., 1., 1.]));
}

/// Which meshes of a model are there
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelFilter {
    /// Which parts of the model are shown, by their [mask](crate::flver_materials::FlverMaterial::mask). Those without a mask always are,
    /// and those with a higher one than there are values never. `None` or empty shows all. Whoever makes it looks at
    /// `Viewport_Enable_Model_Masks`.
    pub masks: Option<Vec<bool>>,
    /// The hair of a body
    pub hides_body_hair: bool,
    /// The head of a body, which is a skull under the face
    pub hides_head: bool,
    /// The face that some bodies of Elden Ring bring themselves
    pub hides_face: bool,
    /// Meshes whose MTD or MATBIN the project doesn't have, which the game can't draw either. Only say so if the project has any.
    pub hides_undefined: bool,
    /// Only the mesh with this number in the model
    pub only: Option<usize>,
}

const HEAD_MASK: u8 = 3;
const FACE_MATERIAL: &str = "P[FG_";

impl ModelFilter {
    pub(super) fn shows(&self, part: &MeshPart) -> bool {
        if self.only.is_some_and(|only| only != part.number) {
            return false;
        }
        let Some(material) = part.material.as_ref().map(|material| material.material()) else { return true };
        let is_face = || {
            let start = material.name.as_bytes().get(..FACE_MATERIAL.len());
            start.is_some_and(|start| start.eq_ignore_ascii_case(FACE_MATERIAL.as_bytes()))
        };
        if (self.hides_body_hair && material.is_body_hair)
            || (self.hides_head && material.mask == Some(HEAD_MASK))
            || (self.hides_face && is_face())
            || (self.hides_undefined && material.definition.is_none())
        {
            return false;
        }
        match (self.masks.as_deref(), material.mask) {
            (None | Some([]), _) | (_, None) => true,
            (Some(masks), Some(mask)) => masks.get(usize::from(mask)).copied().unwrap_or(false),
        }
    }
}

/// Moves the meshes of a model, such as an animation. It keeps the matrices in [`SceneResources::bones`](crate::scene_core::SceneResources).
///
/// After it has moved, call [`MeshProxy::refresh`](super::MeshProxy::refresh).
pub trait MeshPose: Send + Sync {
    /// How a mesh is moved, by its number in the model. `first_vertex` is where its vertices begin in their buffer. `None` leaves it as it
    /// is.
    fn mesh(&self, number: usize, first_vertex: u32) -> Option<PosedMesh>;
}

/// See [`InstanceData`](crate::scene_core::InstanceData)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PosedMesh {
    pub first_bone: u32,
    pub skin: u32,
    /// In place of the mesh's own
    pub transform: Option<Matrix4x4>,
}
