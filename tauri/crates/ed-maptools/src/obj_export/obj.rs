use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use sb_assets::flver::flver2::{FaceSet, Flver2, Mesh};
use sb_assets::flver::{compute_bone_world_matrix, LayoutSemantic, LayoutType, Vertex};
use sb_io::{Matrix4x4, Vector3};
use sb_params::format_f32;

/// What stands on top of both files.
pub(super) const HEADER: &str = "# Exported from the Smithbox Map Editor\n";

/// Writes models one after another as the text of an OBJ (`MapObjExporter`).
pub struct ObjText {
    pub text: String,
    /// Its materials in the order they are first used.
    pub materials: Vec<UsedMaterial>,
    flip_uvs: bool,
    /// The older games keep no node beside a normal that is stored as a colour.
    has_node_in_color: bool,
    names: HashSet<String>,
    objects: HashSet<String>,
    /// The number of the next vertex and UV. They are counted from 1 through the whole file.
    vertex: usize,
    uv: usize,
}

/// A material of the MTL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsedMaterial {
    pub name: String,
    /// The number of the model that was given to [`ObjText::add`].
    pub model: usize,
    /// Of the FLVER, which need not have it.
    pub index: i32,
}

/// A model to write.
#[derive(Debug, Clone, Copy)]
pub struct Placed<'a> {
    /// What the object is called.
    pub name: &'a str,
    /// The name and number of its model.
    pub model: (&'a str, usize),
    pub flver: &'a Flver2,
    /// From the model's space to that of the file.
    pub transform: Matrix4x4,
}

impl ObjText {
    pub fn new(mtl: &str, flip_uvs: bool, has_node_in_color: bool) -> Self {
        Self {
            text: format!("{HEADER}mtllib {mtl}\n\n"),
            materials: Vec::new(),
            flip_uvs,
            has_node_in_color,
            names: HashSet::new(),
            objects: HashSet::new(),
            vertex: 1,
            uv: 1,
        }
    }

    pub fn add(&mut self, placed: &Placed) {
        let name = unique(sanitize(placed.name), &mut self.objects);
        self.line(format_args!("o {name}"));
        let flver = placed.flver;
        let nodes = node_matrices(flver);
        for (index, mesh) in flver.meshes.iter().enumerate() {
            let Some(faces) = shown_faces(mesh).filter(|_| !mesh.vertices.is_empty()) else { continue };
            let material = flver.materials.get(mesh.material_index as usize).map_or("", |material| &material.name);
            // Materials of different models can share a name but not their textures
            let material = sanitize(&format!("{}_{}_{material}", placed.model.0, mesh.material_index));
            self.line(format_args!("g {name}_{index}"));
            self.line(format_args!("usemtl {material}"));
            if self.names.insert(material.clone()) {
                self.materials.push(UsedMaterial { name: material, model: placed.model.1, index: mesh.material_index });
            }
            let transforms = MeshTransforms::new(flver, mesh, &nodes, &placed.transform, self.has_node_in_color);
            self.mesh(mesh, faces, &transforms);
        }
        self.text.push('\n');
    }

    fn mesh(&mut self, mesh: &Mesh, faces: &FaceSet, transforms: &MeshTransforms) {
        let vertices = &mesh.vertices;
        for vertex in vertices {
            let place = vertex.position.transform(&transforms.of(vertex).place);
            self.line(format_args!("v {}", numbers(&[place.x, place.y, place.z])));
        }
        let has_uvs = !vertices[0].uvs.is_empty();
        if has_uvs {
            for vertex in vertices {
                let uv = vertex.uvs.first().copied().unwrap_or_default();
                let v = if self.flip_uvs { 1.0 - uv.y } else { uv.y };
                self.line(format_args!("vt {}", numbers(&[uv.x, v])));
            }
        }
        for vertex in vertices {
            let normal = or_up(vertex.normal).transform_normal(&transforms.of(vertex).normal);
            let normal = normalized(or_up(normal));
            self.line(format_args!("vn {}", numbers(&[normal.x, normal.y, normal.z])));
        }
        let corner = |index: usize| {
            let vertex = index + self.vertex;
            match has_uvs {
                true => format!("{vertex}/{}/{vertex}", index + self.uv),
                false => format!("{vertex}//{vertex}"),
            }
        };
        let triangles = faces.triangulate(vertices.len() < usize::from(u16::MAX), false);
        let mut lines = String::new();
        for triangle in triangles.as_chunks::<3>().0 {
            let corners = [triangle[0] as usize, triangle[1] as usize, triangle[2] as usize];
            if corners.iter().any(|corner| *corner >= vertices.len()) {
                continue;
            }
            let [a, mut b, mut c] = corners;
            // A transform that mirrors turns the faces inside out, unless they are wound the other way with it
            if transforms.of(&vertices[a]).is_mirrored {
                (b, c) = (c, b);
            }
            let _ = writeln!(lines, "f {} {} {}", corner(a), corner(b), corner(c));
        }
        self.text.push_str(&lines);
        self.vertex += vertices.len();
        self.uv += if has_uvs { vertices.len() } else { 0 };
    }

    fn line(&mut self, line: std::fmt::Arguments) {
        // Writing to a string never fails
        let _ = writeln!(self.text, "{line}");
    }
}

/// Where the vertices of a placed model are, as they are exported.
pub fn positions(flver: &Flver2, transform: &Matrix4x4, has_node_in_color: bool) -> Vec<Vector3> {
    let nodes = node_matrices(flver);
    let of_mesh = |mesh| {
        let transforms = MeshTransforms::new(flver, mesh, &nodes, transform, has_node_in_color);
        mesh.vertices.iter().map(move |vertex| vertex.position.transform(&transforms.of(vertex).place))
    };
    flver.meshes.iter().filter(|mesh| shown_faces(mesh).is_some()).flat_map(of_mesh).collect()
}

/// Those of the highest detail.
fn shown_faces(mesh: &Mesh) -> Option<&FaceSet> {
    mesh.face_sets.iter().find(|faces| faces.flags == 0).or(mesh.face_sets.first())
}

fn node_matrices(flver: &Flver2) -> Vec<Matrix4x4> {
    let matrix = |index| compute_bone_world_matrix(&flver.nodes, index).unwrap_or(Matrix4x4::IDENTITY);
    (0..flver.nodes.len()).map(matrix).collect()
}

#[derive(Debug, Clone, Copy)]
struct Transform {
    place: Matrix4x4,
    normal: Matrix4x4,
    is_mirrored: bool,
}

impl Transform {
    fn new(place: Matrix4x4) -> Self {
        let mut turn = place;
        turn.set_translation(Vector3::ZERO);
        let normal = turn.invert().map_or(turn, |inverse| inverse.transpose());
        Self { place, normal, is_mirrored: place.determinant() < 0.0 }
    }
}

/// Meshes that aren't skinned are placed by their node, or each vertex by the one in its normal, as the viewport draws them.
struct MeshTransforms {
    mesh: Transform,
    by_node: Option<HashMap<i32, Transform>>,
}

impl MeshTransforms {
    fn new(flver: &Flver2, mesh: &Mesh, nodes: &[Matrix4x4], placed: &Matrix4x4, has_node_in_color: bool) -> Self {
        if mesh.use_bone_weights {
            return Self { mesh: Transform::new(*placed), by_node: None };
        }
        let layouts =
            mesh.vertex_buffers.iter().filter_map(|buffer| flver.buffer_layouts.get(buffer.layout_index as usize));
        let has_node = layouts.flat_map(|layout| layout.0.iter()).any(|member| {
            member.semantic == LayoutSemantic::Normal
                && match member.r#type {
                    LayoutType::UByte4 | LayoutType::Byte4E => true,
                    LayoutType::Color => has_node_in_color,
                    _ => false,
                }
        });
        if !has_node {
            let node = usize::try_from(mesh.node_index).ok().and_then(|node| nodes.get(node));
            return Self { mesh: Transform::new(node.map_or(*placed, |node| *node * *placed)), by_node: None };
        }
        let mut by_node = HashMap::new();
        for vertex in &mesh.vertices {
            let node = vertex.normal_w & 0xFF;
            if let Some(matrix) = nodes.get(node as usize) {
                by_node.entry(node).or_insert_with(|| Transform::new(*matrix * *placed));
            }
        }
        Self { mesh: Transform::new(*placed), by_node: Some(by_node) }
    }

    fn of(&self, vertex: &Vertex) -> &Transform {
        let by_node = self.by_node.as_ref().and_then(|nodes| nodes.get(&(vertex.normal_w & 0xFF)));
        by_node.unwrap_or(&self.mesh)
    }
}

fn or_up(normal: Vector3) -> Vector3 {
    if normal == Vector3::ZERO {
        Vector3::UNIT_Y
    } else {
        normal
    }
}

fn normalized(vector: Vector3) -> Vector3 {
    let length = vector.dot(vector).sqrt();
    Vector3::new(vector.x / length, vector.y / length, vector.z / length)
}

fn numbers(values: &[f32]) -> String {
    values.iter().map(|value| format_f32(*value)).collect::<Vec<_>>().join(" ")
}

/// A name that OBJ files and Windows allow (`Sanitize`).
pub fn sanitize(name: &str) -> String {
    if name.trim().is_empty() {
        return "unnamed".to_owned();
    }
    let is_bad = |c: char| c.is_whitespace() || c.is_control() || "#\"<>|:*?\\/".contains(c);
    name.chars().map(|c| if is_bad(c) { '_' } else { c }).collect()
}

fn unique(name: String, used: &mut HashSet<String>) -> String {
    let mut names = std::iter::once(name.clone()).chain((1..).map(|number| format!("{name}_{number}")));
    names.find(|name| used.insert(name.clone())).unwrap_or(name)
}
