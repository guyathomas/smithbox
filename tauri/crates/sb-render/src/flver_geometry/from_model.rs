use super::indices::IndexList;
use super::vertex::{channel, pack_uv, sign, PackedVertex, SpeedTreeVertex};
use super::{
    can_be_animation_column, is_tex_coord4, needs_of, node_transforms, tex_coord_slot, uv_scale, uv_sets,
    GeometryOptions, MeshNeeds, ModelGeometry, Parts, VertexFormat, FLVER0_UV_SCALE,
};
use half::f16;
use sb_assets::flver::{flver0, flver2, Flver, LayoutMember, LayoutSemantic, LayoutType, Vertex};
use sb_assets::{Flver0, Flver2};
use sb_io::{Error, Matrix4x4, Result, Vector2, Vector3, Vector4};
use sb_resources::animation_data::{has_bone_indices, rigid_vertex_node};
use wgpu::IndexFormat;

/// A vertex alpha below this counts as less than 1
pub(super) const FULL_ALPHA: f32 = 1.0 - 0.5 / 255.0;

/// For each material whether a mesh with it has vertices of full alpha and others: then its vertex alpha was painted. A mesh
/// without any alpha was not, as the game draws those. Only for games with `has_vertex_alpha_opacity` in
/// [`RenderProfile`](crate::scene_pipeline::RenderProfile).
pub fn fading_materials(model: &Flver2) -> Vec<bool> {
    let mut fading = vec![false; model.materials.len()];
    for mesh in &model.meshes {
        let Some(fades) = usize::try_from(mesh.material_index).ok().and_then(|i| fading.get_mut(i)) else { continue };
        let alphas = || mesh.vertices.iter().map_while(|v| v.colors.first()).map(|color| color.a);
        *fades |= alphas().any(|a| a < FULL_ALPHA) && alphas().any(|a| a >= FULL_ALPHA);
    }
    fading
}

/// Makes the meshes of a model since Dark Souls. `needs` has what each of its materials needs.
pub fn from_flver2(model: &Flver2, needs: &[MeshNeeds], options: GeometryOptions) -> Result<ModelGeometry> {
    let version = model.header.version;
    let scale = uv_scale(version);
    let is_speed_tree = options.has_speed_tree_vertices && model.is_speedtree();
    let mut geometry = ModelGeometry::new(node_transforms(&model.nodes));

    for mesh in &model.meshes {
        let needs = needs_of(needs, mesh.material_index)?;
        let members = members(model, mesh)?;

        let vertices = if is_speed_tree {
            speed_tree_vertices(mesh, &members, scale, needs.format)
        } else {
            let source = UvSource::new(&members, needs, scale);
            mesh.vertices.iter().map(|vertex| source.pack(vertex)).collect()
        };

        let is_long = version > 0x20005 && mesh.vertices.len() > 0xFFFF;
        let mut indices = IndexList::new(if is_long { IndexFormat::Uint32 } else { IndexFormat::Uint16 });
        for face_set in &mesh.face_sets {
            // The levels of a SpeedTree model are whole meshes, which would be drawn over each other
            if (options.all_face_sets && !is_speed_tree) || IndexList::is_full_detail(face_set.flags) {
                let flver2::FaceSet { flags, triangle_strip, cull_backfaces, indices: ref list, .. } = *face_set;
                indices.add(flags, triangle_strip, cull_backfaces, list, false);
            }
        }

        let is_static = !mesh.use_bone_weights;
        let has_node = |m: &&LayoutMember| {
            m.semantic == LayoutSemantic::Normal && matches!(m.r#type, LayoutType::UByte4 | LayoutType::Byte4E)
        };
        let has_node_in_normal = is_static && members.iter().any(has_node);
        let parts = Parts { needs, vertices, indices, is_static, has_node_in_normal, node: mesh.node_index };
        let (mesh, detail) = parts.build(&geometry.nodes);
        geometry.add(mesh, detail);
    }
    Ok(geometry)
}

/// Makes the meshes of a model from Demon's Souls
pub fn from_flver0(model: &Flver0, needs: &[MeshNeeds]) -> Result<ModelGeometry> {
    let mut geometry = ModelGeometry::new(node_transforms(&model.nodes));
    for mesh in &model.meshes {
        let needs = needs_of(needs, mesh.material_index.into())?;
        let nodes = &geometry.nodes;
        // Vertices of a mesh that isn't skinned are stored relative to their nodes. They are moved here, so that an animation
        // moves them from the same pose as the others.
        let has_indices = has_bone_indices(model, mesh);
        let pack = |vertex: &Vertex| {
            let node = (mesh.dynamic == 0).then(|| rigid_vertex_node(mesh, vertex, has_indices)).flatten();
            match node.and_then(|node| nodes.get(usize::try_from(node).ok()?)) {
                Some(node) => pack_flver0(&placed(vertex, node), needs.format),
                None => pack_flver0(vertex, needs.format),
            }
        };
        let vertices = mesh.vertices.iter().map(pack).collect();

        let mut indices = IndexList::new(IndexFormat::Uint16);
        indices.add(0, false, mesh.cull_backfaces, &triangles(model, mesh)?, false);
        let parts =
            Parts { needs, vertices, indices, is_static: mesh.dynamic == 0, has_node_in_normal: false, node: -1 };
        let (built, detail) = parts.build(&geometry.nodes);
        geometry.add(built, detail);
    }
    Ok(geometry)
}

fn triangles(model: &Flver0, mesh: &flver0::Mesh) -> Result<Vec<i32>> {
    mesh.triangulate(model.header.version, false, false)
}

fn placed(vertex: &Vertex, node: &Matrix4x4) -> Vertex {
    let mut vertex = vertex.clone();
    vertex.position = vertex.position.transform(node);
    vertex.normal = vertex.normal.transform_normal(node);
    if let Some(tangent) = vertex.tangents.first_mut() {
        let Vector3 { x, y, z } = tangent.xyz().transform_normal(node);
        *tangent = Vector4::new(x, y, z, tangent.w);
    }
    vertex
}

/// The members of all of the mesh's buffers that its vertices were read from
fn members<'a>(model: &'a Flver2, mesh: &flver2::Mesh) -> Result<Vec<&'a LayoutMember>> {
    let mut members = Vec::new();
    for buffer in &mesh.vertex_buffers {
        let layout = usize::try_from(buffer.layout_index).ok().and_then(|i| model.buffer_layouts.get(i));
        let layout = layout.ok_or_else(|| Error::invalid_data("A vertex buffer has a layout that isn't there"))?;
        members.extend(layout.0.iter().filter(|member| member.is_stored()));
    }
    Ok(members)
}

/// Packs what is the same in all models
fn pack_common(vertex: &Vertex) -> PackedVertex {
    let mut packed = PackedVertex { position: vertex.position, ..PackedVertex::EMPTY };
    packed.set_normal(vertex.normal.normalize(), vertex.normal_w);
    if let Some(&tangent) = vertex.tangents.first() {
        packed.set_tangent(tangent);
    }
    packed
}

fn pack_flver0(vertex: &Vertex, format: VertexFormat) -> PackedVertex {
    let mut packed = pack_common(vertex);
    let uv = |set: usize| vertex.uvs.get(set).map_or([0; 2], |uv| pack_uv(uv.x, uv.y, FLVER0_UV_SCALE));
    let last = vertex.uvs.len().saturating_sub(1);
    packed.uvs = [uv(0), uv(last.min(1)), uv(last)];
    // The shaders multiply by it. The sky has none.
    packed.color = PackedVertex::WHITE;
    if let Some(color) = vertex.colors.first().filter(|_| format != VertexFormat::Sky) {
        packed.set_color(color);
    }
    packed
}

/// Where the UV sets of a mesh's vertices are from. `Vertex` has them in one list, in the order of the layouts.
struct UvSource<'a> {
    needs: &'a MeshNeeds,
    /// What to multiply each set by. `Vertex` has a `Float2` as it is in the file, which is a whole number as in the others.
    scales: Vec<f32>,
    file_scale: f32,
    /// The first set of each of TEXCOORD1 to 3, and whether it was half floats
    tex_coords: [Option<(usize, bool)>; 3],
    animation_column: Option<usize>,
    tex_coord4: Option<usize>,
}

impl<'a> UvSource<'a> {
    fn new(members: &[&LayoutMember], needs: &'a MeshNeeds, file_scale: f32) -> Self {
        let mut source = Self {
            needs,
            scales: Vec::new(),
            file_scale,
            tex_coords: [None; 3],
            animation_column: None,
            tex_coord4: None,
        };
        let mut column_index = 0;
        for member in members.iter().filter(|m| m.semantic == LayoutSemantic::UV) {
            let set = source.scales.len();
            if let Some(slot) = tex_coord_slot(member, needs.blend_tex_coords) {
                source.tex_coords[slot] = Some((set, member.r#type == LayoutType::Half4));
            }
            if needs.has_animation_column && can_be_animation_column(member) && member.index > column_index {
                column_index = member.index;
                source.animation_column = Some(set);
            }
            if is_tex_coord4(member) {
                source.tex_coord4.get_or_insert(set);
            }
            let scale = if member.r#type == LayoutType::Float2 { 1.0 } else { file_scale };
            source.scales.extend(std::iter::repeat_n(scale, uv_sets(member)));
        }
        source
    }

    fn uv(&self, vertex: &Vertex, set: usize) -> [i16; 2] {
        let scale = self.scales.get(set).copied().unwrap_or(self.file_scale);
        vertex.uvs.get(set).map_or([0; 2], |uv| pack_uv(uv.x, uv.y, scale))
    }

    fn pack(&self, vertex: &Vertex) -> PackedVertex {
        let needs = self.needs;
        let mut packed = pack_common(vertex);
        let last = vertex.uvs.len().saturating_sub(1);
        packed.uvs = [0, last.min(needs.max_uv_sets - 1), needs.third_uv.min(last)].map(|set| self.uv(vertex, set));

        if needs.format == VertexFormat::Standard && needs.reads_vertex_color {
            packed.color = PackedVertex::WHITE;
        }
        if needs.format != VertexFormat::Standard || needs.reads_vertex_color {
            if let Some(color) = vertex.colors.first() {
                packed.set_color(color);
            }
        }
        if needs.format == VertexFormat::Uv3 {
            if let Some(uv) = needs.fade_uv.and_then(|set| vertex.uvs.get(set)) {
                packed.fade = Some(channel(uv.x));
            }
        }
        if needs.format == VertexFormat::Deform {
            self.pack_tex_coords(vertex, &mut packed);
        }
        packed
    }

    fn pack_tex_coords(&self, vertex: &Vertex, packed: &mut PackedVertex) {
        for (slot, tex_coord) in self.tex_coords.iter().enumerate() {
            match *tex_coord {
                Some((set, true)) => {
                    let bits = pair(vertex, set).map(|value| half_bits(value, self.file_scale));
                    packed.half_tex_coord = bits;
                }
                Some((set, false)) => packed.set_tex_coord(slot, bytes(vertex, set)),
                None => {}
            }
        }
        if let Some(set) = self.animation_column {
            packed.set_animation_column(bytes(vertex, set));
        }
        if self.needs.is_laser {
            packed.set_swelling(self.tex_coord4.map_or([0; 4], |set| bytes(vertex, set)));
        }
    }
}

/// The four numbers of a member that `Vertex` has as two UV sets
fn pair(vertex: &Vertex, set: usize) -> [f32; 4] {
    let uv = |set: usize| vertex.uvs.get(set).copied().unwrap_or_default();
    let (first, second) = (uv(set), uv(set + 1));
    [first.x, first.y, second.x, second.y]
}

fn bytes(vertex: &Vertex, set: usize) -> [u8; 4] {
    pair(vertex, set).map(|value| (value * 255.0).round_ties_even() as i32 as u8)
}

/// `Vertex` reads half floats as if they were whole numbers, so this gets them back
fn half_bits(value: f32, file_scale: f32) -> u16 {
    (value * file_scale).round_ties_even() as i32 as u16
}

/// The layouts of SpeedTree models don't describe their vertices. See the version for files.
fn speed_tree_vertices(
    mesh: &flver2::Mesh,
    members: &[&LayoutMember],
    scale: f32,
    format: VertexFormat,
) -> Vec<PackedVertex> {
    let has_geometry = members.first().is_some_and(|member| member.r#type == LayoutType::Half4);
    let pack = |vertex: &Vertex| {
        let uvs = &vertex.uvs;
        if !has_geometry || uvs.len() < 4 {
            return PackedVertex::ZERO;
        }
        let half = |value: f32| f16::from_bits(half_bits(value, scale)).to_f32();
        let signed = |value: f32| value * 2.0 - 1.0;
        let end = &uvs[uvs.len() - 4..];
        let vertex = SpeedTreeVertex {
            position: Vector3::new(half(uvs[0].x), half(uvs[0].y), half(uvs[1].x)),
            uv: Vector2::new(half(uvs[2].x), half(uvs[2].y)),
            normal: Vector3::new(signed(end[0].x), signed(end[0].y), signed(end[1].x)),
            tangent: Vector3::new(signed(end[2].x), signed(end[2].y), signed(end[3].x)),
            handedness: sign(signed(end[1].y)),
        };
        PackedVertex::speed_tree(&vertex, scale, format)
    };
    mesh.vertices.iter().map(pack).collect()
}
