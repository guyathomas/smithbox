//! LightShellFiles. The model has to use the game's own vertex layout, skeleton,
//! material and container. One static mesh supplies all those defaults.
use super::material::{self, Paths};
use sb_assets::{
    flver::{flver2, Node, Vertex},
    Flver0, Flver2,
};
use sb_containers::{read_file_with, unwrap_dcx, write_file, BinderFile, Bnd3, Bnd4, DcxType, ReadOptions};
use sb_contract::{AppError, Result};
use sb_io::{Vector3, Vector4};

struct Bounds {
    min: Vector3,
    max: Vector3,
}

impl Bounds {
    fn of(points: &[Vector3]) -> Result<Self> {
        if points.is_empty() || !points.len().is_multiple_of(3) || points.len() > i32::MAX as usize {
            return Err(AppError::invalid("The shell must contain complete triangles"));
        }
        let mut min = Vector3::splat(f32::MAX);
        let mut max = Vector3::splat(f32::MIN);
        for &point in points {
            if !finite(point) {
                return Err(AppError::invalid("Invalid light-shell point"));
            }
            min = min.min(point);
            max = max.max(point);
        }
        if !finite(max - min) || !finite(max + min) {
            return Err(AppError::invalid("Shell coordinates are out of range"));
        }
        Ok(Self { min, max })
    }

    fn nodes(&self, nodes: &mut [Node], old: &str, new: &str) {
        for node in nodes {
            node.bounding_box_min = self.min;
            node.bounding_box_max = self.max;
            node.name = replace(&node.name, old, new);
        }
    }
}

fn finite(v: Vector3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

fn replace(text: &str, old: &str, new: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut start = 0;
    for (index, _) in text.to_ascii_lowercase().match_indices(&old.to_ascii_lowercase()) {
        result.push_str(&text[start..index]);
        result.push_str(new);
        start = index + old.len();
    }
    result.push_str(&text[start..]);
    result
}

fn normal(v: Vector3, fallback: Vector3) -> Result<Vector3> {
    let length = v.length_squared();
    if !length.is_finite() {
        return Err(AppError::invalid("Shell triangles are out of range"));
    }
    Ok(if length > 1e-12 { v.normalize() } else { fallback })
}

fn vertices(template: &Vertex, triangles: &[Vector3]) -> Result<Vec<Vertex>> {
    let mut out = Vec::with_capacity(triangles.len());
    for &[a, b, c] in triangles.as_chunks::<3>().0 {
        let n = normal((b - a).cross(c - a), Vector3::UNIT_Y)?;
        let t = normal(b - a, Vector3::UNIT_X)?;
        let bt = n.cross(t);
        let mut vertex = template.clone();
        vertex.normal = n;
        // SoulsFormats' FLVER.Vertex copy constructor leaves NormalW zeroed.
        vertex.normal_w = 0;
        vertex.bitangent = Vector4::new(bt.x, bt.y, bt.z, 1.);
        vertex.uvs.fill(Vector3::ZERO);
        vertex.tangents.fill(Vector4::new(t.x, t.y, t.z, 1.));
        for position in [a, b, c] {
            vertex.position = position;
            out.push(vertex.clone());
        }
    }
    Ok(out)
}

enum Binder {
    Old(Bnd3),
    New(Bnd4),
}
impl Binder {
    fn files(&mut self) -> &mut Vec<BinderFile> {
        match self {
            Self::Old(b) => &mut b.files,
            Self::New(b) => &mut b.files,
        }
    }

    /// Prefer the full mesh to the reduced _S model even when it comes later.
    fn primary(&mut self) -> Option<&mut BinderFile> {
        let files = self.files();
        let (index, _) = files
            .iter()
            .enumerate()
            .filter_map(|(index, f)| {
                let path = f.name.as_deref()?.to_ascii_lowercase();
                path.ends_with(".flver").then_some((index, path.ends_with("_s.flver")))
            })
            .min_by_key(|&(_, small)| small)?;
        let main = files.swap_remove(index);
        files.clear();
        files.push(main);
        files.first_mut()
    }
    fn write(&self, compression: DcxType) -> Result<Vec<u8>> {
        Ok(match self {
            Self::Old(b) => write_file(b, compression)?,
            Self::New(b) => write_file(b, compression)?,
        })
    }
}

enum Model {
    Old(Flver0),
    New(Flver2),
}

pub struct Shell {
    binder: Option<Binder>,
    outer: DcxType,
    model: Model,
    inner: DcxType,
    pub plain: bool,
}

fn invalid() -> AppError {
    AppError::invalid("Invalid or unsupported light-shell model")
}

impl Shell {
    pub fn open(bytes: &[u8], options: &ReadOptions) -> Result<Option<Self>> {
        let (raw, outer) = unwrap_dcx(bytes, options)?;
        let mut binder = match raw.get(..4) {
            Some(b"BND3") => Some(Binder::Old(read_file_with(&raw, options)?.0)),
            Some(b"BND4") => Some(Binder::New(read_file_with(&raw, options)?.0)),
            _ => None,
        };
        let (data, inner) = match binder.as_mut() {
            Some(b) => {
                let Some(entry) = b.primary() else { return Ok(None) };
                unwrap_dcx(&entry.bytes, options)?
            }
            None => (raw, outer),
        };
        let (model, plain) = match data.get(..12) {
            Some([b'F', b'L', b'V', b'E', b'R', _, endian, _, a, b, c, d]) => {
                let bytes = [*a, *b, *c, *d];
                let version = if *endian == b'B' { i32::from_be_bytes(bytes) } else { i32::from_le_bytes(bytes) };
                if version >= 0x20000 {
                    let mut model = read_file_with::<Flver2>(&data, options)?.0;
                    let Some(index) = model
                        .meshes
                        .iter()
                        .position(|m| !m.use_bone_weights && !m.vertices.is_empty() && !m.face_sets.is_empty())
                    else {
                        return Ok(None);
                    };
                    if model.materials.is_empty() {
                        return Ok(None);
                    }
                    let mut mesh = model.meshes.swap_remove(index);
                    let index = (mesh.material_index.max(0) as usize).min(model.materials.len() - 1);
                    let mat = model.materials.swap_remove(index);
                    let plain = material::plain(&mat.name, &mat.mtd);
                    mesh.material_index = 0;
                    model.meshes = vec![mesh];
                    model.materials = vec![mat];
                    (Model::New(model), plain)
                } else {
                    let mut model = read_file_with::<Flver0>(&data, options)?.0;
                    let Some(index) = model.meshes.iter().position(|m| m.dynamic == 0 && !m.vertices.is_empty()) else {
                        return Ok(None);
                    };
                    if model.materials.is_empty() {
                        return Ok(None);
                    }
                    let mut mesh = model.meshes.swap_remove(index);
                    let index = (mesh.material_index as usize).min(model.materials.len() - 1);
                    let mat = model.materials.swap_remove(index);
                    let plain = material::plain(&mat.name, &mat.mtd);
                    mesh.material_index = 0;
                    model.meshes = vec![mesh];
                    model.materials = vec![mat];
                    (Model::Old(model), plain)
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(Self { binder, outer, model, inner, plain }))
    }

    pub fn build(
        mut self,
        triangles: &[Vector3],
        old: &str,
        new: &str,
        from: &str,
        to: &str,
        albedo: Option<&str>,
    ) -> Result<Vec<u8>> {
        if old.is_empty() || !old.is_ascii() {
            return Err(invalid());
        }
        let mut paths = Paths::new(from.get(..3).ok_or_else(invalid)?, to.get(..3).ok_or_else(invalid)?, albedo);
        let bounds = Bounds::of(triangles)?;
        let bytes = match &mut self.model {
            Model::New(f) => {
                build_new(f, triangles, &bounds, &mut paths)?;
                bounds.nodes(&mut f.nodes, old, new);
                write_file(f, self.inner)?
            }
            Model::Old(f) => {
                if f.header.vertex_index_size == 16 && triangles.len() > 65536 {
                    return Err(AppError::invalid("Too many vertices for this model"));
                }
                for tex in &mut f.materials[0].textures {
                    paths.retarget(tex.param_name.as_deref().unwrap_or_default(), &mut tex.path);
                }
                let mesh = &mut f.meshes[0];
                mesh.vertices = vertices(&mesh.vertices[0], triangles)?;
                mesh.indices = (0..triangles.len() as i32).collect();
                mesh.triangle_strip = false;
                mesh.cull_backfaces = false;
                f.dummies.clear();
                f.header.bounding_box_min = bounds.min;
                f.header.bounding_box_max = bounds.max;
                bounds.nodes(&mut f.nodes, old, new);
                write_file(f, self.inner)?
            }
        };
        let Some(mut binder) = self.binder else { return Ok(bytes) };
        let entry = binder.files().first_mut().ok_or_else(invalid)?;
        let name = entry.name.as_mut().ok_or_else(invalid)?;
        *name = replace(&replace(name, old, new), from, to);
        entry.bytes = bytes;
        binder.write(self.outer)
    }
}

fn build_new(f: &mut Flver2, triangles: &[Vector3], bounds: &Bounds, paths: &mut Paths<'_>) -> Result<()> {
    let mat = &mut f.materials[0];
    if let Some(gx) = f.gx_lists.get(mat.gx_index as usize) {
        f.gx_lists = vec![gx.clone()];
        mat.gx_index = 0;
    }
    for tex in &mut mat.textures {
        paths.retarget(&tex.param_name, &mut tex.path);
    }
    let mesh = &mut f.meshes[0];
    let mut layouts: Vec<_> = mesh.vertex_buffers.iter().map(|b| b.layout_index).collect();
    layouts.sort_unstable();
    layouts.dedup();
    f.buffer_layouts = layouts
        .iter()
        .map(|&id| f.buffer_layouts.get(id as usize).cloned().ok_or_else(invalid))
        .collect::<Result<Vec<_>>>()?;
    for buffer in &mut mesh.vertex_buffers {
        buffer.layout_index = layouts.binary_search(&buffer.layout_index).map_err(|_| invalid())? as i32;
    }
    mesh.vertices = vertices(&mesh.vertices[0], triangles)?;
    mesh.face_sets.truncate(1);
    let set = &mut mesh.face_sets[0];
    set.flags = 0;
    set.triangle_strip = false;
    set.cull_backfaces = false;
    set.indices = (0..triangles.len() as i32).collect();
    if let Some(b) = &mut mesh.bounding_box {
        *b = if b.unk != Vector3::ZERO || f.header.version >= 0x2001A {
            flver2::BoundingBoxes {
                unk: (bounds.min + bounds.max) / 2.,
                min: (bounds.max - bounds.min) / 2.,
                max: Vector3::ZERO,
            }
        } else {
            flver2::BoundingBoxes { min: bounds.min, max: bounds.max, unk: Vector3::ZERO }
        };
    }
    f.header.bounding_box_min = bounds.min;
    f.header.bounding_box_max = bounds.max;
    f.dummies.clear();
    Ok(())
}
