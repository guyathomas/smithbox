//! Loading map collision (loose or split binder) and asset collision (including nested object binders).
//! Placement is separate. A model used by many parts only has to be decoded once.

use super::{Triangles, NO_MATERIAL};
use sb_containers::{unwrap_dcx, BinderFileHeader, Bnd3Reader, Bnd4Reader, Bxf3Reader, Bxf4Reader, ReadOptions};
use sb_havok::{file::read_compendium, HavokCompendium, HavokDocument, HavokProfile, ObjectGraph, ObjectId};
use sb_hkgeom::{collision, shapes::Shape};
use sb_io::{Error, Result};
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    sync::Arc,
};

pub fn normalize_name(path: &str) -> String {
    let mut name = file_name(path).to_lowercase();
    while name.len() > 4 && (name.ends_with(".dcx") || name.ends_with(".hkx")) {
        name.truncate(name.len() - 4)
    }
    name
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or_default()
}

pub fn is_legacy(game: &str) -> bool {
    matches!(game, "DES" | "DS1" | "DS1R")
}

pub fn is_player_hit_filter(game: &str, filter: i32) -> bool {
    filter == if matches!(game, "DS2" | "DS2S") { 100 } else { 8 }
}

pub fn map_binder_paths(game: &str, map: &str, layer: char) -> Option<(String, String)> {
    let area = map.get(..3)?;
    let number = map.get(1..)?;
    let folder = match game {
        "DS2" | "DS2S" => "model/map".to_owned(),
        "DS3" | "SDT" | "BB" | "DB_NT" | "DS1R" => format!("map/{map}"),
        _ => format!("map/{area}/{map}"),
    };
    let stem = format!("{folder}/{layer}{number}.hkx");
    Some((format!("{stem}bhd"), format!("{stem}bdt")))
}

pub fn map_collision_source(game: &str, map: &str, model: &str, layer: char) -> Option<(String, Option<String>)> {
    let number = model.get(1..)?;
    let area = map.get(1..3)?;
    let stem = format!("{layer}{number}");
    Some(match game {
        "DES" => (format!("map/{map}/{stem}.hkx"), None),
        "DS1" => (format!("map/{map}/{stem}A{area}.hkx"), None),
        _ => {
            let entry = match game {
                "DS1R" => format!("{stem}A{area}"),
                "DS2" | "DS2S" => stem,
                _ => format!("{layer}{}_{number}", &map[1..]),
            };
            (map_binder_paths(game, map, layer)?.0, Some(entry))
        }
    })
}

enum Archive {
    Bnd3(Bnd3Reader),
    Bnd4(Bnd4Reader),
    Bxf3(Bxf3Reader),
    Bxf4(Bxf4Reader),
}

impl Archive {
    fn files(&self) -> &[BinderFileHeader] {
        match self {
            Self::Bnd3(b) => &b.files,
            Self::Bnd4(b) => &b.files,
            Self::Bxf3(b) => &b.files,
            Self::Bxf4(b) => &b.files,
        }
    }
    fn read(&self, header: &BinderFileHeader) -> Result<Cow<'_, [u8]>> {
        match self {
            Self::Bnd3(b) => b.read_file(header),
            Self::Bnd4(b) => b.read_file(header),
            Self::Bxf3(b) => b.read_file(header),
            Self::Bxf4(b) => b.read_file(header),
        }
    }
    fn compendium(
        &self,
        header: &BinderFileHeader,
        profile: &'static HavokProfile,
        options: &ReadOptions,
    ) -> Result<Arc<HavokCompendium>> {
        let bytes = self.read(header)?;
        let (plain, _) = unwrap_dcx(&bytes, options)?;
        Ok(Arc::new(read_compendium(&plain, profile)?))
    }
}

/// Keeps the data in the binder until an individual mesh is needed.
pub struct MapBinder {
    profile: &'static HavokProfile,
    options: ReadOptions,
    compendium: Option<Arc<HavokCompendium>>,
    entries: HashMap<String, usize>,
    archive: Archive,
}

impl MapBinder {
    pub fn read_at<E: From<Error>>(
        mut read: impl FnMut(&str) -> std::result::Result<Option<Arc<[u8]>>, E>,
        game: &str,
        bhd_path: &str,
        options: &ReadOptions,
    ) -> std::result::Result<Option<Self>, E> {
        let Some(profile) = HavokProfile::from_game(game) else { return Ok(None) };
        let Some(i) = bhd_path.to_ascii_lowercase().rfind("bhd") else { return Ok(None) };
        let bdt_path = format!("{}bdt{}", &bhd_path[..i], &bhd_path[i + 3..]);
        let Some(bhd) = read(bhd_path)? else { return Ok(None) };
        let Some(bdt) = read(&bdt_path)? else { return Ok(None) };
        let archive = if is_legacy(game) {
            Archive::Bxf3(Bxf3Reader::new(&bhd, bdt.to_vec(), options)?)
        } else {
            Archive::Bxf4(Bxf4Reader::new(&bhd, bdt.to_vec(), options)?)
        };
        let mut compendium = None;
        let mut entries = HashMap::new();
        for (i, f) in archive.files().iter().enumerate() {
            let Some(name) = &f.name else { continue };
            let lower = name.to_ascii_lowercase();
            if compendium.is_none() && lower.contains(".compendium") {
                compendium = Some(archive.compendium(f, profile, options)?);
            }
            if lower.contains(".hkx") {
                entries.entry(normalize_name(name)).or_insert(i);
            }
        }
        Ok(Some(Self { profile, options: *options, compendium, entries, archive }))
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    pub fn contains(&self, name: &str) -> bool {
        self.entries.contains_key(&normalize_name(name))
    }

    pub fn read_triangles(&self, name: &str, errors: &mut Vec<String>) -> Result<Option<Triangles>> {
        let Some(&i) = self.entries.get(&normalize_name(name)) else { return Ok(None) };
        let data = self.archive.read(&self.archive.files()[i])?;
        read_triangles(&data, self.profile, self.compendium.as_ref(), &self.options, name, errors).map(Some)
    }
}

/// Missing containers or entries give None. A malformed file gives an error. A file with individual
/// bad shapes can still contribute, and the caller receives diagnostics for all the skipped shapes.
pub fn read_collision_file<E: From<Error>>(
    mut read: impl FnMut(&str) -> std::result::Result<Option<Arc<[u8]>>, E>,
    game: &str,
    path: &str,
    names: &[&str],
    options: &ReadOptions,
    errors: &mut Vec<String>,
) -> std::result::Result<Option<Triangles>, E> {
    let Some(profile) = HavokProfile::from_game(game) else { return Ok(None) };
    if path.is_empty() {
        return Ok(None);
    }
    let lower = path.to_ascii_lowercase();
    if lower.contains(".hkxbhd") && !is_hkx(&lower) {
        let Some(binder) = MapBinder::read_at(read, game, path, options)? else { return Ok(None) };
        for name in names.iter().filter(|n| !n.is_empty()) {
            if let Some(mesh) = binder.read_triangles(name, errors)? {
                return Ok(Some(mesh));
            }
        }
        return Ok(None);
    }
    let Some(bytes) = read(path)? else { return Ok(None) };
    if is_hkx(&lower) {
        return Ok(Some(read_triangles(&bytes, profile, None, options, path, errors)?));
    }
    let mut asset = Asset::default();
    let wanted = names.iter().filter(|n| !n.is_empty()).map(|n| normalize_name(n)).collect();
    asset.collect(&bytes, profile, options, &wanted, 0)?;
    let Some((name, data)) = asset.matched.or(asset.single) else { return Ok(None) };
    Ok(Some(read_triangles(&data, profile, asset.compendium.as_ref(), options, &name, errors)?))
}

fn is_hkx(lower: &str) -> bool {
    lower.ends_with(".hkx") || lower.ends_with(".hkx.dcx")
}

#[derive(Default)]
struct Asset {
    matched: Option<(String, Vec<u8>)>,
    single: Option<(String, Vec<u8>)>,
    count: usize,
    compendium: Option<Arc<HavokCompendium>>,
}

impl Asset {
    fn collect(
        &mut self,
        bytes: &[u8],
        profile: &'static HavokProfile,
        options: &ReadOptions,
        wanted: &HashSet<String>,
        depth: u8,
    ) -> Result<()> {
        let (plain, _) = unwrap_dcx(bytes, options)?;
        let binder = if plain.starts_with(b"BND3") {
            Archive::Bnd3(Bnd3Reader::new(plain.into_owned(), options)?)
        } else {
            Archive::Bnd4(Bnd4Reader::new(plain.into_owned(), options)?)
        };
        for f in binder.files() {
            let Some(name) = f.name.as_deref().map(file_name) else { continue };
            let lower = name.to_ascii_lowercase();
            if lower.contains(".compendium") {
                if self.compendium.is_none() {
                    self.compendium = Some(binder.compendium(f, profile, options)?)
                }
            } else if is_hkx(&lower) {
                self.count += 1;
                if self.count > 1 {
                    self.single = None
                }
                if self.matched.is_none() && wanted.contains(&normalize_name(name)) {
                    self.matched = Some((name.to_owned(), binder.read(f)?.into_owned()));
                } else if self.count == 1 {
                    self.single = Some((name.to_owned(), binder.read(f)?.into_owned()));
                }
            } else if depth < 2 && lower.contains("bnd") {
                self.collect(&binder.read(f)?, profile, options, wanted, depth + 1)?;
            }
        }
        Ok(())
    }
}

pub fn read_triangles(
    bytes: &[u8],
    profile: &'static HavokProfile,
    compendium: Option<&Arc<HavokCompendium>>,
    options: &ReadOptions,
    name: &str,
    errors: &mut Vec<String>,
) -> Result<Triangles> {
    let (data, _) = unwrap_dcx(bytes, options)?;
    triangles_of(&HavokDocument::read(&data, profile, compendium)?, name, errors)
}

pub fn triangles_of(document: &HavokDocument, name: &str, errors: &mut Vec<String>) -> Result<Triangles> {
    let graph = &document.objects;
    let mut triangles = Triangles::default();
    let mut report = |shape: Option<ObjectId>, error: Error| {
        let class = shape.and_then(|id| graph.get(id)).map(|r| r.ty().identity.clone());
        errors.push(format!("{name}: {}: {error}", class.as_deref().unwrap_or("shape")));
    };
    if graph.objects_of("hknpPhysicsSceneData").next().is_none()
        && graph.objects_of("hknpPhysicsSystemData").next().is_none()
    {
        let meshes = collision::submeshes(graph);
        for mesh in &meshes.meshes {
            triangles.add_unknown(mesh)
        }
        for (shape, error) in meshes.errors {
            report(shape, error)
        }
    } else {
        for body in collision::bodies(graph)? {
            let Some(shape) = body.shape else { continue };
            if let Err(error) = add_body(graph, &body, shape, &mut triangles) {
                report(Some(shape), error)
            }
            check_size(triangles.vertices.len())?;
        }
    }
    Ok(triangles)
}

// Match sb_hkgeom's point budget for the entire document, including repeated instances.
fn check_size(count: usize) -> Result<()> {
    if count > 3 << 24 {
        return Err(Error::invalid_data("Too many collision triangles"));
    }
    Ok(())
}

fn add_body(graph: &ObjectGraph, body: &collision::Body, shape: ObjectId, triangles: &mut Triangles) -> Result<()> {
    let transform = body.transform();
    let Some(Shape::CompressedMesh(mesh)) = Shape::read(graph, shape)? else {
        triangles.add_unknown(&collision::body_triangles(graph, body)?);
        return Ok(());
    };
    let materials = crate::shapes::materials_by_key(graph, shape, mesh.bits_per_key)?;
    let shift = 32u32.wrapping_sub(mesh.bits_per_key as u32);
    for triangle in collision::compressed_triangles(&mesh)? {
        let material = materials.get(&triangle.key.wrapping_shr(shift)).copied().unwrap_or(NO_MATERIAL);
        triangles.add(triangle.vertices.map(|v| v.transform(&transform)), material);
    }
    for child in mesh.extern_shapes {
        let mut extra = Vec::new();
        collision::append_triangles(graph, child.shape, &(child.transform * transform), &mut extra)?;
        triangles.add_unknown(&extra);
        check_size(triangles.vertices.len())?;
    }
    Ok(())
}
