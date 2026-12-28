//! Geometry conventions of MapObjExporter. The file-wide vertex and UV bases are
//! independent: a FLVER with no UVs must not advance the next mesh's UV base.
use std::collections::HashSet;
use std::io::Write;

use crate::obj_export::obj::{node_matrices, shown_faces, MeshTransforms};
use indexmap::IndexMap;
use sb_assets::flver::flver2::{FaceSet, Mesh};
use sb_assets::Flver2;
use sb_contract::{AppError, ProjectType, Result};
use sb_io::{Matrix4x4, Vector3};
use sb_params::format_f32 as number;

use super::Options;

pub(super) const HEADER: &str = "# Exported from the Smithbox Map Editor";

pub fn sanitize(name: &str) -> String {
    if name.trim().is_empty() {
        return "unnamed".into();
    }
    name.chars()
        .map(|c| if c.is_whitespace() || c.is_control() || "#<>:\"/\\|?*".contains(c) { '_' } else { c })
        .collect()
}

fn unique(base: String, used: &mut HashSet<String>) -> String {
    let mut candidate = base.clone();
    let mut i = 0;
    while !used.insert(candidate.clone()) {
        i += 1;
        candidate = format!("{base}_{i}");
    }
    candidate
}

pub(crate) struct Obj<W, T> {
    out: W,
    vertex: usize,
    uv: usize,
    used: HashSet<String>,
    pub materials: IndexMap<String, T>,
    flip: bool,
    color_node: bool,
    transform: Option<Matrix4x4>,
}

impl<T> Obj<Vec<u8>, T> {
    pub(crate) fn take_text(&mut self) -> String {
        String::from_utf8(std::mem::take(&mut self.out)).expect("OBJ text is UTF-8")
    }
}

impl<W: Write, T> Obj<W, T> {
    pub(super) fn new(out: W, name: &str, game: ProjectType, options: &Options, centre: Vector3) -> Result<Self> {
        let sign = if options.mirror_x { -1. } else { 1. };
        let offset = if options.centre_at_origin { -centre } else { Vector3::ZERO };
        let transform = Matrix4x4::from_translation(offset) * Matrix4x4::from_scale(Vector3::new(sign, 1., 1.));
        let color_node = !matches!(game, ProjectType::NR | ProjectType::DS1 | ProjectType::DS1R);
        Self::writer(out, &format!("{name}.mtl"), options.flip_uvs, color_node, Some(transform))
    }

    pub(crate) fn writer(
        mut out: W,
        mtl: &str,
        flip: bool,
        color_node: bool,
        transform: Option<Matrix4x4>,
    ) -> Result<Self> {
        writeln!(out, "{HEADER}\nmtllib {mtl}\n")?;
        Ok(Self {
            out,
            vertex: 1,
            uv: 1,
            used: HashSet::new(),
            materials: IndexMap::new(),
            flip,
            color_node,
            transform,
        })
    }

    pub fn part(
        &mut self,
        entity: &str,
        model: &str,
        world: Matrix4x4,
        flver: &Flver2,
        material: impl Fn(usize) -> T,
    ) -> Result<()> {
        let object = unique(sanitize(entity), &mut self.used);
        writeln!(self.out, "o {object}")?;
        let transform = self.transform.map_or(world, |m| world * m);
        let nodes = node_matrices(flver);
        for (i, mesh) in flver.meshes.iter().enumerate() {
            if mesh.vertices.is_empty() {
                continue;
            }
            let Some(set) = shown_faces(mesh) else {
                continue;
            };
            let index = mesh.material_index;
            let label = flver.materials.get(index as usize).map_or("", |m| m.name.as_str());
            let name = sanitize(&format!("{model}_{index}_{label}"));
            self.materials.entry(name.clone()).or_insert_with(|| material(i));
            writeln!(self.out, "g {object}_{i}\nusemtl {name}")?;
            let transforms = MeshTransforms::new(flver, mesh, &nodes, &transform, self.color_node);
            self.mesh(mesh, set, &transforms)?;
        }
        writeln!(self.out)?;
        Ok(())
    }

    fn mesh(&mut self, mesh: &Mesh, faces: &FaceSet, transforms: &MeshTransforms) -> Result<()> {
        let has_uv = !mesh.vertices[0].uvs.is_empty();
        for v in &mesh.vertices {
            let p = v.position.transform(&transforms.of(v).place);
            vector(&mut self.out, "v", p)?;
        }
        if has_uv {
            for v in &mesh.vertices {
                let uv = v.uvs.first().ok_or_else(|| AppError::invalid("Incomplete UV channel in the mesh"))?;
                if !uv.x.is_finite() || !uv.y.is_finite() {
                    return Err(AppError::invalid("Non-finite texture coordinates"));
                }
                writeln!(self.out, "vt {} {}", number(uv.x), number(if self.flip { 1. - uv.y } else { uv.y }))?;
            }
        }
        for v in &mesh.vertices {
            let normal = if v.normal == Vector3::ZERO { Vector3::UNIT_Y } else { v.normal };
            let n = normal.transform_normal(&transforms.of(v).normal);
            vector(&mut self.out, "vn", if n == Vector3::ZERO { Vector3::UNIT_Y } else { n.normalize() })?;
        }
        for face in faces.triangulate(mesh.vertices.len() < u16::MAX as usize, false).as_chunks::<3>().0 {
            let mut corners = [face[0] as usize, face[1] as usize, face[2] as usize];
            if corners.iter().any(|&i| i >= mesh.vertices.len()) {
                continue;
            }
            if transforms.of(&mesh.vertices[corners[0]]).is_mirrored {
                corners.swap(1, 2)
            }
            write!(self.out, "f")?;
            for i in corners {
                let n = self.vertex + i;
                if has_uv {
                    write!(self.out, " {n}/{}/{n}", self.uv + i)?
                } else {
                    write!(self.out, " {n}//{n}")?
                }
            }
            writeln!(self.out)?;
        }
        self.vertex += mesh.vertices.len();
        if has_uv {
            self.uv += mesh.vertices.len()
        }
        Ok(())
    }

    pub fn finish(mut self) -> Result<IndexMap<String, T>> {
        self.out.flush()?;
        Ok(self.materials)
    }
}

fn vector(out: &mut impl Write, kind: &str, v: Vector3) -> Result<()> {
    if ![v.x, v.y, v.z].into_iter().all(f32::is_finite) {
        return Err(AppError::invalid("Non-finite model coordinates"));
    }
    writeln!(out, "{kind} {} {} {}", number(v.x), number(v.y), number(v.z))?;
    Ok(())
}

/// The texture callback supplies relative names. Missing textures leave usable untextured materials.
pub(crate) fn mtl<T>(
    materials: &IndexMap<String, T>,
    mut paths: impl FnMut(&T) -> Result<[Option<String>; 4]>,
    alpha: impl Fn(&str) -> bool,
) -> Result<String> {
    let mut out = format!("{HEADER}\n\n");
    for (name, bindings) in materials {
        out.push_str(&format!("newmtl {name}\n"));
        let [albedo, normal, specular, emissive] = paths(bindings)?;
        out.push_str(if albedo.is_some() { "Kd 1.0 1.0 1.0\n" } else { "Kd 0.8 0.8 0.8\n" });
        out.push_str("Ks 0.0 0.0 0.0\nillum 2\n");
        if let Some(a) = albedo {
            out.push_str(&format!("map_Kd {a}\n"));
            if alpha(&a) {
                out.push_str(&format!("map_d {a}\n"))
            }
        }
        if let Some(n) = normal {
            out.push_str(&format!("map_Bump {n}\nnorm {n}\n"))
        }
        if let Some(s) = specular {
            out.push_str(&format!("map_Ks {s}\n"))
        }
        if let Some(e) = emissive {
            out.push_str(&format!("Ke 1.0 1.0 1.0\nmap_Ke {e}\n"))
        }
        out.push('\n');
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_assets::flver::{
        flver2::{Material, VertexBuffer},
        BufferLayout, LayoutMember, LayoutSemantic, LayoutType, Node, Vertex,
    };

    fn model() -> Flver2 {
        let vertices =
            [Vector3::ZERO, Vector3::UNIT_X, Vector3::UNIT_Z].map(|position| Vertex { position, ..Default::default() });
        let first = Mesh {
            vertices: vertices.to_vec(),
            face_sets: vec![
                FaceSet { flags: 1, indices: vec![1, 2, 0], ..Default::default() },
                FaceSet { indices: vec![0, 1, 2, 0, 4, 1], ..Default::default() },
            ],
            ..Default::default()
        };
        let mut second = first.clone();
        for v in &mut second.vertices {
            v.uvs.push(Vector3::new(v.position.x, v.position.z, 0.))
        }
        Flver2 {
            materials: vec![Material { name: "oak #1".into(), ..Default::default() }],
            meshes: vec![first, second],
            ..Default::default()
        }
    }

    #[test]
    fn invalid_uvs_stop_the_export() {
        let mut data = model();
        data.meshes[1].vertices[0].uvs[0].y = f32::NAN;
        let mut out = Obj::new(Vec::new(), "area", ProjectType::ER, &Options::default(), Vector3::ZERO).unwrap();
        assert!(out.part("gate", "m0", Matrix4x4::IDENTITY, &data, |i| i).is_err());
    }

    #[test]
    fn obj_and_mtl_reference_text_for_two_meshes_with_one_uv_channel() {
        let mut bytes = Vec::new();
        let mut out = Obj::new(
            &mut bytes,
            "area",
            ProjectType::ER,
            &Options { flip_uvs: true, ..Default::default() },
            Vector3::ZERO,
        )
        .unwrap();
        out.part("west gate", "m0", Matrix4x4::IDENTITY, &model(), |i| i).unwrap();
        let materials = out.finish().unwrap();
        assert_eq!(materials.len(), 1);
        assert_eq!(materials["m0_0_oak__1"], 0);
        assert_eq!(
            String::from_utf8(bytes).unwrap(),
            concat!(
                "# Exported from the Smithbox Map Editor\nmtllib area.mtl\n\n",
                "o west_gate\ng west_gate_0\nusemtl m0_0_oak__1\n",
                "v 0 0 0\nv 1 0 0\nv 0 0 1\nvn 0 1 0\nvn 0 1 0\nvn 0 1 0\nf 1//1 2//2 3//3\n",
                "g west_gate_1\nusemtl m0_0_oak__1\n",
                "v 0 0 0\nv 1 0 0\nv 0 0 1\nvt 0 1\nvt 1 1\nvt 0 0\n",
                "vn 0 1 0\nvn 0 1 0\nvn 0 1 0\nf 4/1/4 5/2/5 6/3/6\n\n"
            )
        );
        let text =
            mtl(&materials, |_| Ok(["a", "n", "s", "e"].map(|s| Some(format!("Textures/{s}.png")))), |_| true).unwrap();
        assert_eq!(
            text,
            concat!(
                "# Exported from the Smithbox Map Editor\n\n",
                "newmtl m0_0_oak__1\nKd 1.0 1.0 1.0\nKs 0.0 0.0 0.0\nillum 2\n",
                "map_Kd Textures/a.png\nmap_d Textures/a.png\nmap_Bump Textures/n.png\n",
                "norm Textures/n.png\nmap_Ks Textures/s.png\nKe 1.0 1.0 1.0\nmap_Ke Textures/e.png\n\n"
            )
        );
    }

    #[test]
    fn negative_scale_transforms_normals_and_per_vertex_nodes_before_flipping_winding() {
        let mut model = model();
        model.meshes.truncate(1);
        model.nodes = vec![
            Node { translation: Vector3::UNIT_X, ..Default::default() },
            Node { translation: Vector3::UNIT_Y, parent_index: 0, ..Default::default() },
        ];
        model.meshes[0].node_index = 0;
        model.meshes[0].vertices[0].normal_w = 257;
        model.meshes[0].vertices[0].normal = Vector3::new(1., 1., 0.);
        model.meshes[0].vertex_buffers.push(VertexBuffer::default());
        model.buffer_layouts.push(BufferLayout(vec![LayoutMember::new(LayoutType::Color, LayoutSemantic::Normal, 0)]));
        let world =
            Matrix4x4::from_scale(Vector3::new(2., 1., 1.)) * Matrix4x4::from_translation(Vector3::new(10., 0., 0.));
        let options = Options { mirror_x: true, centre_at_origin: true, ..Default::default() };
        let render = |game| {
            let mut bytes = Vec::new();
            let mut out = Obj::new(&mut bytes, "scene", game, &options, Vector3::new(10., 0., 0.)).unwrap();
            for _ in 0..2 {
                out.part("gate", "m0", world, &model, |_| ()).unwrap();
            }
            out.finish().unwrap();
            String::from_utf8(bytes).unwrap()
        };
        let text = render(ProjectType::ER);
        assert!(text.contains("v -2 1 0\nv -4 0 0"), "{text}");
        assert!(text.contains("vn -0.4472136 0.8944272 0"), "{text}");
        assert!(text.contains("f 1//1 3//3 2//2"));
        assert!(text.contains("o gate_1\n"));
        assert!(text.contains("f 4//4 6//6 5//5"));
        assert!(render(ProjectType::NR).contains("v -2 0 0\nv -4 0 0"));
    }
}
