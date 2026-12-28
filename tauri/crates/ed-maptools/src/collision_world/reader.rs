use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sb_collision::shapes::materials_by_key;
use sb_containers::{unwrap_dcx, BinderFile, Bnd3, Bnd4, Bxf3, Bxf4, ReadOptions};
use sb_contract::{AppError, ProjectType, Result};
use sb_havok::file::read_compendium;
use sb_havok::{HavokCompendium, HavokDocument, HavokFileInfo, HavokProfile};
use sb_hkgeom::collision::{append_triangles, bodies, compressed_triangles, submeshes, Body};
use sb_hkgeom::shapes::Shape;
use sb_io::{Matrix4x4, Vector3};

/// The material of a triangle whose shape has none.
pub const NO_MATERIAL: u32 = u32::MAX;

/// How deep the binders of an asset are looked into.
const BINDER_DEPTH: usize = 2;

/// The triangles of a collision with their materials (`FirstPersonTriangles`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Triangles {
    /// Three for each triangle.
    pub points: Vec<Vector3>,
    /// One for each triangle.
    pub materials: Vec<u32>,
}

/// A game's files by their paths, such as `map/m10/m10_00_00_00/l10_00_00_00.hkxbhd`.
pub type ReadFile<'a> = &'a (dyn Fn(&str) -> Option<Vec<u8>> + Sync);

/// Where the collision of a part is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapSource {
    /// A binder's header, or the collision itself.
    pub path: String,
    /// Its name in the binder.
    pub entry: Option<String>,
}

/// Whether the player slides on a material of the Souls games instead of standing on it.
pub fn is_slide(material: u32) -> bool {
    material != NO_MATERIAL && matches!(material / 100 % 10, 4 | 5)
}

/// The name of a file without its folder and extensions, in lower case.
pub fn normalize_name(path: &str) -> String {
    let mut name = path.rsplit(['/', '\\']).next().unwrap_or(path).to_ascii_lowercase();
    while let Some(length) = [".dcx", ".hkx"].iter().find_map(|end| Some(name.strip_suffix(end)?.len())) {
        if length == 0 {
            break;
        }
        name.truncate(length);
    }
    name
}

/// Whether a collision part with this filter stops the player. The others are for enemies, objects or the camera.
pub fn stops_player(game: ProjectType, hit_filter: i128) -> bool {
    hit_filter == if is_ds2(game) { 100 } else { 8 }
}

fn is_ds2(game: ProjectType) -> bool {
    matches!(game, ProjectType::DS2 | ProjectType::DS2S)
}

/// The file with the collision of a part (`MapCollisionSource`). `layer` is `h`, `l` or `f`. `None` for names that are too
/// short.
pub fn map_source(game: ProjectType, map: &str, model: &str, layer: char) -> Option<MapSource> {
    use ProjectType::{BB, DB_NT, DES, DS1, DS1R, DS3, SDT};
    let (number, map_number) = (model.get(1..)?, map.get(1..)?);
    let area = map.get(1..3)?;
    let folder = match game {
        _ if is_ds2(game) => "model/map".to_owned(),
        DES | DS1 | DS1R | BB | DS3 | SDT | DB_NT => format!("map/{map}"),
        _ => format!("map/m{area}/{map}"),
    };
    let (path, entry) = match game {
        DES => (format!("{folder}/{layer}{number}.hkx"), None),
        DS1 => (format!("{folder}/{layer}{number}A{area}.hkx"), None),
        _ => {
            let entry = match game {
                DS1R => format!("{layer}{number}A{area}"),
                _ if is_ds2(game) => format!("{layer}{number}"),
                _ => format!("{layer}{map_number}_{number}"),
            };
            (format!("{folder}/{layer}{map_number}.hkxbhd"), Some(entry))
        }
    };
    Some(MapSource { path, entry })
}

/// The collision files of a map, unread.
pub struct MapBinder {
    files: HashMap<String, Vec<u8>>,
    profile: &'static HavokProfile,
    compendium: Option<Arc<HavokCompendium>>,
}

impl MapBinder {
    /// `None` when the game has no such binder.
    pub fn read(read: ReadFile, game: ProjectType, path: &str, options: &ReadOptions) -> Result<Option<Self>> {
        let Some(profile) = HavokProfile::from_game(&format!("{game:?}")) else { return Ok(None) };
        let Some(at) = path.to_ascii_lowercase().rfind("bhd") else { return Ok(None) };
        let data_path = format!("{}bdt{}", &path[..at], &path[at + 3..]);
        let Some((header, data)) = read(path).and_then(|header| Some((header, read(&data_path)?))) else {
            return Ok(None);
        };
        let is_old = matches!(game, ProjectType::DES | ProjectType::DS1 | ProjectType::DS1R);
        let files = if is_old {
            Bxf3::read_with(&header, &data, options)?.files
        } else {
            Bxf4::read_with(&header, &data, options)?.files
        };
        let mut binder = Self { files: HashMap::new(), profile, compendium: None };
        for file in files {
            let Some(name) = file.name.as_deref().map(str::to_ascii_lowercase) else { continue };
            if name.contains(".compendium") && binder.compendium.is_none() {
                binder.compendium = Some(compendium_of(&file, profile, options)?);
            } else if name.contains(".hkx") {
                binder.files.entry(normalize_name(&name)).or_insert(file.bytes);
            }
        }
        Ok(Some(binder))
    }

    /// `None` when it isn't there. What can't be read is told to `report`.
    pub fn triangles(&self, name: &str, options: &ReadOptions, report: &mut dyn FnMut(String)) -> Option<Triangles> {
        let data = self.files.get(&normalize_name(name))?;
        read_triangles(data, self.profile, self.compendium.as_ref(), name, options, report)
    }
}

fn compendium_of(
    file: &BinderFile,
    profile: &'static HavokProfile,
    options: &ReadOptions,
) -> Result<Arc<HavokCompendium>> {
    Ok(Arc::new(read_compendium(&unwrap_dcx(&file.bytes, options)?.0, profile)?))
}

fn read_triangles(
    data: &[u8],
    profile: &'static HavokProfile,
    compendium: Option<&Arc<HavokCompendium>>,
    name: &str,
    options: &ReadOptions,
    report: &mut dyn FnMut(String),
) -> Option<Triangles> {
    let read = || -> Result<HavokDocument> {
        let (data, _) = unwrap_dcx(data, options)?;
        let compendium = compendium.filter(|_| HavokFileInfo::read(&data).uses_compendium);
        Ok(HavokDocument::read(&data, profile, compendium)?)
    };
    match read() {
        Ok(document) => Some(triangles_of(&document, name, report)),
        Err(error) => {
            report(format!("{name}: {}", error.message));
            None
        }
    }
}

/// The triangles of a loose collision file.
pub fn read_loose(
    read: ReadFile,
    game: ProjectType,
    path: &str,
    options: &ReadOptions,
    report: &mut dyn FnMut(String),
) -> Option<Triangles> {
    let profile = HavokProfile::from_game(&format!("{game:?}"))?;
    read_triangles(&read(path)?, profile, None, path, options, report)
}

/// The collision of a document in the space of its part. Shapes that can't be read are left out and told to `report`.
pub fn triangles_of(document: &HavokDocument, name: &str, report: &mut dyn FnMut(String)) -> Triangles {
    let graph = &document.objects;
    let mut triangles = Triangles::default();
    let has_scene = |class: &str| graph.objects_of(class).next().is_some();
    if !has_scene("hknpPhysicsSceneData") && !has_scene("hknpPhysicsSystemData") {
        let found = submeshes(graph);
        for (_, error) in found.errors {
            report(format!("{name}: {error}"));
        }
        for mesh in found.meshes {
            triangles.add_unknown(&mesh);
        }
        return triangles;
    }
    let bodies = bodies(graph).unwrap_or_else(|error| {
        report(format!("{name}: {error}"));
        Vec::new()
    });
    for body in bodies {
        // What was read of a body before it failed stays
        if let Err(error) = triangles.add_body(document, &body) {
            report(format!("{name}: {}", error.message));
        }
    }
    triangles
}

impl Triangles {
    pub fn len(&self) -> usize {
        self.materials.len()
    }

    pub fn is_empty(&self) -> bool {
        self.materials.is_empty()
    }

    fn add_unknown(&mut self, points: &[Vector3]) {
        let count = points.len() / 3;
        self.points.extend(&points[..count * 3]);
        self.materials.extend(std::iter::repeat_n(NO_MATERIAL, count));
    }

    fn add_body(&mut self, document: &HavokDocument, body: &Body) -> Result<()> {
        let Some(shape) = body.shape else { return Ok(()) };
        let (graph, transform) = (&document.objects, body.transform());
        let mut others = Vec::new();
        if let Some(Shape::CompressedMesh(mesh)) = Shape::read(graph, shape)? {
            let materials = materials_by_key(graph, shape, mesh.bits_per_key)?;
            let shift = 32_u32.wrapping_sub(mesh.bits_per_key as u32);
            for triangle in compressed_triangles(&mesh)? {
                self.points.extend(triangle.vertices.map(|point| point.transform(&transform)));
                let material = materials.get(&triangle.key.wrapping_shr(shift));
                self.materials.push(material.copied().unwrap_or(NO_MATERIAL));
            }
            for instance in &mesh.extern_shapes {
                append_triangles(graph, instance.shape, &(instance.transform * transform), &mut others)?;
            }
        } else {
            append_triangles(graph, shape, &transform, &mut others)?;
        }
        self.add_unknown(&others);
        Ok(())
    }

    /// The same triangles somewhere in the world.
    pub fn placed(&self, world: &Matrix4x4) -> Self {
        let points = self.points.iter().map(|point| point.transform(world)).collect();
        Self { points, materials: self.materials.clone() }
    }
}

/// The collision in the file of an asset: the one with one of these names, or the only one. The others are skeletons,
/// cloth and broken pieces, so then the asset has none.
pub fn read_asset(
    read: ReadFile,
    game: ProjectType,
    path: &str,
    names: &[&str],
    options: &ReadOptions,
    report: &mut dyn FnMut(String),
) -> Option<Triangles> {
    let profile = HavokProfile::from_game(&format!("{game:?}"))?;
    let data = read(path)?;
    let wanted: HashSet<_> = names.iter().filter(|name| !name.is_empty()).map(|name| normalize_name(name)).collect();
    let mut found = Found { files: Vec::new(), compendium: None, profile, options };
    if let Err(error) = found.collect(&data, 0) {
        report(format!("{path}: {}", error.message));
        return None;
    }
    let Found { mut files, compendium, .. } = found;
    let index = files.iter().position(|(name, _)| wanted.contains(&normalize_name(name)));
    let (name, data) = files.swap_remove(index.or((files.len() == 1).then_some(0))?);
    read_triangles(&data, profile, compendium.as_ref(), &name, options, report)
}

struct Found<'a> {
    files: Vec<(String, Vec<u8>)>,
    compendium: Option<Arc<HavokCompendium>>,
    profile: &'static HavokProfile,
    options: &'a ReadOptions,
}

impl Found<'_> {
    /// Looks for collision in a binder and in those within it.
    fn collect(&mut self, data: &[u8], depth: usize) -> Result<()> {
        use sb_io::SoulsFile;
        let (data, _) = unwrap_dcx(data, self.options)?;
        // Some of the older games have both kinds
        let files = if data.starts_with(b"BND3") {
            Bnd3::from_bytes(&data).map_err(AppError::from)?.files
        } else {
            Bnd4::from_bytes(&data).map_err(AppError::from)?.files
        };
        for file in files {
            let name = file.name.as_deref().unwrap_or_default();
            let name = name.rsplit(['/', '\\']).next().unwrap_or(name).to_owned();
            let lower = name.to_ascii_lowercase();
            if lower.contains(".compendium") {
                if self.compendium.is_none() {
                    self.compendium = Some(compendium_of(&file, self.profile, self.options)?);
                }
            } else if lower.ends_with(".hkx") || lower.ends_with(".hkx.dcx") {
                self.files.push((name, file.bytes));
            } else if depth < BINDER_DEPTH && lower.contains("bnd") {
                self.collect(&file.bytes, depth + 1)?;
            }
        }
        Ok(())
    }
}
