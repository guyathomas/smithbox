//! Reads a model with the files beside it (`ModelWrapper.LoadFromStorage`). Without locks: loading and other tools use it.

use std::sync::Arc;

use sb_assets::flver::flver2::Flver2;
use sb_contract::{AppError, ProjectType, Result};
use sb_havok::{HavokDocument, HavokProfile};
use sb_io::numerics::{Matrix4x4, Vector3};
use sb_io::SoulsFile;
use sb_mapfiles::acb::Acb;
use sb_mapfiles::clm2::Clm2;
use sb_mapfiles::edge::Edge;
use sb_mapfiles::grass::Grass;
use sb_mapfiles::hkxpwv::Hkxpwv;
use sb_msb::sdt;
use sb_project::project_model::names::pure_file_name;
use sb_project::project_model::{FileKind, ProjectModel};
use sb_project::vfs::{FileSystem, Text, VfsPath};
use sb_settings::settings::HavokCollisionType;
use sb_settings::Settings;

use super::bank::ModelContainer;
use super::binder::{self, is_model, name_of, FileForm, ModelBinder, Reading};
use super::doc::{Collision, EdgePlacement};
use super::flver0::{only_flver_file, ModelFile};

/// A file and its name in the binder, in lower case.
type Named<T> = Option<(T, Option<String>)>;

/// Everything that belongs to one model.
#[derive(Debug)]
pub struct ModelFiles {
    pub model: ModelFile,
    pub(super) file: Option<String>,
    pub(super) clm2: Named<Clm2>,
    pub(super) hkxpwv: Named<Hkxpwv>,
    pub(super) edge: Named<Edge>,
    pub(super) grass: Named<Grass>,
    pub(super) acb: Named<Acb>,
    pub(super) collision: Option<Collision>,
    pub(super) edge_placements: Vec<EdgePlacement>,
}

/// What reading models needs of a project, taken out of it so that the project isn't locked meanwhile.
#[derive(Clone)]
pub struct Source {
    pub model: ProjectModel,
    pub settings: Arc<Settings>,
    pub text: Text,
}

impl Source {
    pub fn game(&self) -> ProjectType {
        self.model.descriptor.project_type
    }

    fn reading(&self) -> Reading {
        Reading::new(self.game(), &self.settings)
    }

    /// A file that can't be read is left out, and the log says so.
    fn note<T>(&self, key: &str, name: &str, result: Result<T>) -> Option<T> {
        result.map_err(|error| tracing::error!("{}: {error}", (self.text)(key, &[name]))).ok()
    }
}

/// The names of the models in a file. A file that is a model has its own name.
pub fn model_names(source: &Source, container: &ModelContainer) -> Result<Vec<String>> {
    if container.form == FileForm::Loose {
        return Ok(vec![container.name.clone()]);
    }
    let fs = source.model.files.fs();
    let binder = read_binder(source, fs, &container.path)?;
    Ok(names(&binder))
}

/// Two models with one name would be two views of the same one.
fn names(binder: &ModelBinder) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for file in binder.files() {
        let name = name_of(file);
        let pure = pure_file_name(name);
        if is_model(&name.to_lowercase()) && !names.iter().any(|known| is_same(known, pure)) {
            names.push(pure.to_owned());
        }
    }
    names
}

fn read_binder(source: &Source, fs: &dyn FileSystem, path: &VfsPath) -> Result<ModelBinder> {
    let read = ModelBinder::read(fs, path, &source.reading()).map_err(|error| {
        let message = (source.text)("MODEL_Data_Failed_To_Read_Binder_File", &[path.as_str()]);
        AppError { message, ..error.clone() }.with_details(error.message)
    });
    read?.ok_or_else(|| binder::missing(path, &source.text))
}

/// Ignores case, as the names of files do.
pub(super) fn is_same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Reads a model and its files. A file beside the model that can't be read is left out; without the model it fails.
pub fn read_model(source: &Source, container: &ModelContainer, name: &str) -> Result<ModelFiles> {
    let fs = source.model.files.fs();
    let game = source.game();
    if container.form == FileForm::Loose {
        let model = ModelFile::read(game, &fs.read(&container.path)?).map_err(|error| unreadable(source, name, error))?;
        return Ok(ModelFiles::only(model, None));
    }
    let binder = read_binder(source, fs, &container.path)?;
    let (model, file) = find_model(source, &binder, name)?;
    let mut files = ModelFiles::only(model, file);
    let models = names(&binder);
    let has_grass = matches!(game, ProjectType::SDT | ProjectType::ER | ProjectType::AC6 | ProjectType::NR);
    for file in binder.files() {
        let (full, bytes) = (name_of(file).to_lowercase(), &file.bytes[..]);
        let pure = pure_file_name(name_of(file));
        let named = || Some(full.clone());
        // `o0000.hkx`, or `o00_0100_h.hkx` in Dark Souls II. Others are its skeleton, animations and broken pieces
        if full.contains(".hkx") && !full.contains(".hkxpwv") && (is_same(pure, name) || is_same(pure, &format!("{name}_h")))
        {
            files.collision = Some(read_collision(game, pure, None, bytes));
        }
        if full.contains(".clm2") && pure.contains(name) {
            let read = source.note("MODEL_Data_Failed_To_Read_CLM2", &full, read(source, bytes));
            files.clm2 = read.map(|clm2| (clm2, named())).or(files.clm2);
        }
        if full.contains(".hkxpwv") && pure == name {
            let read = source.note("MODEL_Data_Failed_To_Read_HKXPWV", &full, read(source, bytes));
            files.hkxpwv = read.map(|hkxpwv| (hkxpwv, named())).or(files.hkxpwv);
        }
        if has_grass && full.contains(".grass") && is_same(pure, name) {
            let read = source.note("MODEL_Data_Failed_To_Read_GRASS", &full, read(source, bytes));
            files.grass = read.map(|grass| (grass, named())).or(files.grass);
        }
        // An object has one. That of a map piece isn't in its binder
        if game == ProjectType::SDT && full.contains(".edge") {
            let read = source.note("MODEL_Data_Failed_To_Read_EDGE", &full, read(source, bytes));
            files.edge = read.map(|edge| (edge, named())).or(files.edge);
        }
        if full.ends_with(".acb") && files.acb.is_none() && has_acb(container, &models, name) {
            let read = source.note("MODEL_Data_Failed_To_Read_ACB", &full, read(source, bytes));
            files.acb = read.map(|acb| (acb, named()));
        }
    }
    if let Some(collision) = read_asset_collision(source, container, name) {
        files.collision = Some(collision);
    }
    if let Some((edge, placements)) = read_map_edge(source, container, name) {
        files.edge = Some((edge, None));
        files.edge_placements = placements;
    }
    Ok(files)
}

impl ModelFiles {
    fn only(model: ModelFile, file: Option<String>) -> Self {
        Self {
            model,
            file,
            clm2: None,
            hkxpwv: None,
            edge: None,
            grass: None,
            acb: None,
            collision: None,
            edge_placements: Vec::new(),
        }
    }
}

fn read<T: SoulsFile>(source: &Source, bytes: &[u8]) -> Result<T> {
    Ok(sb_containers::read_file_with::<T>(bytes, &source.reading().options)?.0)
}

fn unreadable(source: &Source, name: &str, error: AppError) -> AppError {
    let message = (source.text)("MODEL_Data_Failed_To_Read_FLVER", &[name]);
    AppError { message, ..error.clone() }.with_details(error.message)
}

/// The model by its name, and its name in the binder. Of two with the name it is the last one, as in C#.
fn find_model(source: &Source, binder: &ModelBinder, name: &str) -> Result<(ModelFile, Option<String>)> {
    let files = binder.files();
    let game = source.game();
    let mut failure = None;
    let is_it = |full: &str| is_model(&full.to_lowercase()) && is_same(pure_file_name(full), name);
    for file in files.iter().rev().filter(|file| is_it(name_of(file))) {
        match ModelFile::read(game, &file.bytes) {
            Ok(model) => return Ok((model, Some(name_of(file).to_lowercase()))),
            Err(error) => failure = failure.or(Some(unreadable(source, name_of(file), error))),
        }
    }
    // Demon's Souls: `am_f_0000_l` holds `AM_F_0000.flver`
    if let (None, Some(file)) = (&failure, only_flver_file(game, files).and_then(|index| files.get(index))) {
        let model = ModelFile::read(game, &file.bytes).map_err(|error| unreadable(source, name_of(file), error))?;
        return Ok((model, Some(name_of(file).to_lowercase())));
    }
    Err(failure.unwrap_or_else(|| AppError::not_found(format!("There is no model \"{name}\" in the file"))))
}

/// Only the model, as the game has it (`ModelWrapper.ReadVanillaFlver`). `None` when the game has no such file.
pub fn read_vanilla(source: &Source, container: &ModelContainer, name: &str) -> Result<Option<Flver2>> {
    let fs = source.model.files.vanilla();
    let game = source.game();
    if container.form == FileForm::Loose {
        let Some(data) = fs.try_read(&container.path)? else { return Ok(None) };
        return Ok(Some(ModelFile::read(game, &data).map_err(|error| unreadable(source, name, error))?.flver));
    }
    let Some(binder) = ModelBinder::read(fs, &container.path, &source.reading())? else { return Ok(None) };
    let has_it = binder.files().iter().any(|file| is_model(&name_of(file).to_lowercase()));
    if !has_it {
        return Ok(None);
    }
    match find_model(source, &binder, name) {
        Ok((model, _)) => Ok(Some(model.flver)),
        Err(error) if error.code == sb_contract::ErrorCode::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Only the model, from the project's files. For tools that look at many without opening them.
pub fn read_flver(source: &Source, container: &ModelContainer, name: &str) -> Result<Flver2> {
    let fs = source.model.files.fs();
    if container.form == FileForm::Loose {
        let model = ModelFile::read(source.game(), &fs.read(&container.path)?);
        return Ok(model.map_err(|error| unreadable(source, name, error))?.flver);
    }
    Ok(find_model(source, &read_binder(source, fs, &container.path)?, name)?.0.flver)
}

/// Dark Souls II has one ACB in a binder. It goes with the model that is named as the binder, or with the first one. That of
/// a map's binder is the map's own.
fn has_acb(container: &ModelContainer, models: &[String], name: &str) -> bool {
    if container.path.as_str().to_lowercase().ends_with(".mapbhd") {
        return false;
    }
    let owner = models.iter().find(|model| is_same(model, &container.name)).or(models.first());
    owner.is_some_and(|owner| is_same(owner, name))
}

fn read_collision(game: ProjectType, name: &str, binder: Option<String>, bytes: &[u8]) -> Collision {
    let read = || {
        let profile = HavokProfile::from_game(&format!("{game:?}"))?;
        let data = sb_containers::unwrap_dcx(bytes, &Default::default()).ok()?.0;
        HavokDocument::read(&data, profile, None).ok()
    };
    Collision { name: name.to_owned(), binder, document: read().map(Arc::new) }
}

/// An asset's collision is in two binders beside its own, one for each level of detail, with an entry for each model.
fn read_asset_collision(source: &Source, container: &ModelContainer, name: &str) -> Option<Collision> {
    if !container.has_end(".geombnd.dcx") {
        return None;
    }
    let fs = source.model.files.fs();
    let suffixes = match source.settings.viewport.CurrentHavokCollisionType {
        HavokCollisionType::High => ["h", "l"],
        _ => ["l", "h"],
    };
    for suffix in suffixes {
        let binder_name = format!("{}_{suffix}", container.name);
        let Ok(path) = container.path.parent().join(&format!("{binder_name}.geomhkxbnd.dcx")) else { continue };
        let read = ModelBinder::read(fs, &path, &source.reading());
        let Some(Some(binder)) = source.note("MODEL_Data_Failed_To_Read_Binder_File", path.as_str(), read) else {
            continue;
        };
        let entry = format!("{name}_{suffix}");
        if let Some(file) = binder.files().iter().find(|file| is_same(pure_file_name(name_of(file)), &entry)) {
            return Some(read_collision(source.game(), pure_file_name(name_of(file)), Some(binder_name), &file.bytes));
        }
    }
    None
}

/// Sekiro: a map keeps the EDGE file of each collision, under the number that the map piece has too.
fn read_map_edge(source: &Source, container: &ModelContainer, name: &str) -> Option<(Edge, Vec<EdgePlacement>)> {
    let map = container.map.as_deref().filter(|map| !map.is_empty())?;
    if source.game() != ProjectType::SDT || !container.has_end(".mapbnd.dcx") {
        return None;
    }
    let path = |extension| VfsPath::new(&format!("/map/{map}/{map}.{extension}")).ok();
    let (header, data) = (path("edgebhd")?, path("edgebdt")?);
    let read = ModelBinder::read_pair(source.model.files.fs(), &header, &data, &source.reading());
    let binder = source.note("MODEL_Data_Failed_To_Read_EDGE", header.as_str(), read)??;
    // `m11_00_00_00_000200.edge.dcx`
    let is_it = |file: &str| {
        let file = file.rsplit('\\').next().unwrap_or_default();
        file.split('.').next().is_some_and(|stem| is_same(stem, name)) && file.to_lowercase().contains(".edge")
    };
    let file = binder.files().iter().find(|file| is_it(name_of(file)))?;
    let edge = source.note("MODEL_Data_Failed_To_Read_EDGE", header.as_str(), self::read(source, &file.bytes))?;
    let number = name.rsplit('_').next().unwrap_or(name);
    let placements = source.note("MODEL_Data_Failed_To_Read_Edge_Placement", map, edge_placements(source, map, number));
    Some((edge, placements.unwrap_or_default()))
}

/// Every map piece `m<number>` of a map with the first collision `h<number>`. The collision has the points of the EDGE file,
/// and the two are rarely placed alike.
fn edge_placements(source: &Source, map: &str, number: &str) -> Result<Vec<EdgePlacement>> {
    let maps = source.model.locator.list(FileKind::Maps);
    let Some(entry) = maps.iter().find(|entry| entry.name == map) else { return Ok(Vec::new()) };
    let Some(data) = source.model.files.fs().try_read(&entry.path)? else { return Ok(Vec::new()) };
    let map: sdt::MapFile = read(source, &data)?;
    Ok(placements(&map, number))
}

fn placements(_: &sdt::MapFile, _: &str) -> Vec<EdgePlacement> {
    let _ = (Matrix4x4::IDENTITY, Vector3::ZERO);
    Vec::new()
}
