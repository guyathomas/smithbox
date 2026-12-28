//! Reads a model with the files beside it (`ModelWrapper.LoadFromStorage`). Without locks: loading and other tools use it.

use std::f32::consts::PI;
use std::sync::Arc;

use sb_assets::flver::flver2::Flver2;
use sb_containers::{BinderFile, DcxType};
use sb_contract::{AppError, ProjectType, Result};
use sb_havok::{HavokDocument, HavokProfile};
use sb_io::SoulsFile;
use sb_io::{Matrix4x4, Quaternion, Vector3};
use sb_mapfiles::acb::Acb;
use sb_mapfiles::clm2::Clm2;
use sb_mapfiles::edge::Edge;
use sb_mapfiles::grass::Grass;
use sb_mapfiles::hkxpwv::Hkxpwv;
use sb_msb::sdt::{self, parts::Part, parts::PartData};
use sb_project::project_model::names::pure_file_name;
use sb_project::project_model::{FileKind, ProjectModel};
use sb_project::vfs::{Text, VfsPath};
use sb_settings::settings::HavokCollisionType;
use sb_settings::Settings;

use super::bank::ModelContainer;
use super::binder::{self, is_model, name_of, FileForm, ModelBinder, Reading};
use super::doc::{Collision, EdgePlacement};
use super::flver0::{only_flver_file, ModelFile};

/// A file beside a model that was read.
#[derive(Debug)]
pub(super) struct FileRead<T> {
    pub data: T,
    pub compression: DcxType,
    /// Its name in the binder, in lower case. `None` for one of a map.
    pub file: Option<String>,
}

/// Everything that belongs to one model.
#[derive(Debug)]
pub struct ModelFiles {
    /// The model's own name, as the file spells it.
    pub name: String,
    pub model: ModelFile,
    pub(super) file: Option<String>,
    pub(super) clm2: Option<FileRead<Clm2>>,
    pub(super) hkxpwv: Option<FileRead<Hkxpwv>>,
    pub(super) edge: Option<FileRead<Edge>>,
    pub(super) grass: Option<FileRead<Grass>>,
    pub(super) acb: Option<FileRead<Acb>>,
    pub(super) collision: Option<Collision>,
    pub(super) edge_placements: Option<Vec<EdgePlacement>>,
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

    pub(super) fn reading(&self) -> Result<Reading> {
        Reading::new(self.game(), &self.settings)
    }

    /// An error with the text that C# has for it. What went wrong is in the details.
    pub(super) fn failed(&self, key: &str, name: &str, error: AppError) -> AppError {
        let details = match error.details {
            Some(details) => format!("{}\n{details}", error.message),
            None => error.message,
        };
        AppError { code: error.code, message: (self.text)(key, &[name]), details: Some(details) }
    }

    /// Something beside the model that can't be read is left out, and the log says so.
    fn note<T>(&self, key: &str, name: &str, result: Result<T>) -> Option<T> {
        result.map_err(|error| tracing::error!("{}", self.failed(key, name, error))).ok()
    }

    fn model(&self, name: &str, data: &[u8]) -> Result<ModelFile> {
        let read = self.reading()?.model(self.game(), data);
        read.map_err(|error| self.failed("MODEL_Data_Failed_To_Read_FLVER", name, error))
    }

    /// A file of the binder that goes with the model.
    fn read_beside<T: SoulsFile>(&self, key: &str, name: &str, data: &[u8]) -> Option<FileRead<T>> {
        let (data, compression) = self.note(key, name, self.reading().and_then(|reading| reading.file(data)))?;
        Some(FileRead { data, compression, file: Some(name.to_owned()) })
    }
}

/// The names of the models in a file. A file that is a model has its own name.
pub fn model_names(source: &Source, container: &ModelContainer) -> Result<Vec<String>> {
    if container.form == FileForm::Loose {
        return Ok(vec![container.name.clone()]);
    }
    let binder = read_binder(source, &container.path)?;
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

fn read_binder(source: &Source, path: &VfsPath) -> Result<ModelBinder> {
    let read = source.reading().and_then(|reading| ModelBinder::read(source.model.files.fs(), path, &reading));
    let read = read.map_err(|error| source.failed("MODEL_Data_Failed_To_Read_Binder_File", path.as_str(), error))?;
    read.ok_or_else(|| binder::missing(path, &source.text))
}

/// Ignores case, as the names of files do.
pub(crate) fn is_same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// `IsGrassGame`
pub fn has_grass(game: ProjectType) -> bool {
    matches!(game, ProjectType::SDT | ProjectType::ER | ProjectType::AC6 | ProjectType::NR)
}

/// Reads a model and its files. A file beside the model that can't be read is left out; without the model it fails. The only
/// model of a file is found by any name, and the answer has its own.
pub fn read_model(source: &Source, container: &ModelContainer, name: &str) -> Result<ModelFiles> {
    if container.form == FileForm::Loose {
        let model = source.model(name, &source.model.files.fs().read(&container.path)?)?;
        return Ok(ModelFiles::only(container.name.clone(), model, None));
    }
    let binder = read_binder(source, &container.path)?;
    source.model_from_binder(container, name, &binder)
}

impl Source {
    /// Decode the identical model and sidecars from an already validated binder.
    /// A character conversion can prepare this snapshot before writing anything.
    pub fn model_from_binder(
        &self,
        container: &ModelContainer,
        name: &str,
        binder: &ModelBinder,
    ) -> Result<ModelFiles> {
        let source = self;
        let game = source.game();
        let (model, file) = find_model(source, binder, name)?.ok_or_else(|| no_model(name))?;
        let own_name = pure_file_name(&file).to_owned();
        let name = &*own_name;
        let mut files = ModelFiles::only(own_name.clone(), model, Some(file.to_lowercase()));
        let models = names(binder);
        // Of two files that fit it is the last one that can be read, as in C#
        for file in binder.files() {
            let (full, bytes) = (name_of(file).to_lowercase(), &file.bytes[..]);
            let pure = pure_file_name(name_of(file));
            // `o0000.hkx`, or `o00_0100_h.hkx` in Dark Souls II. Others are its skeleton, animations and broken pieces
            let is_collision = is_same(pure, name) || is_same(pure, &format!("{name}_h"));
            if full.contains(".hkx") && !full.contains(".hkxpwv") && is_collision {
                files.collision = Some(read_collision(source, pure, None, bytes));
            }
            if full.contains(".clm2") && pure.contains(name) {
                files.clm2 = source.read_beside("MODEL_Data_Failed_To_Read_CLM2", &full, bytes).or(files.clm2);
            }
            if full.contains(".hkxpwv") && pure == name {
                files.hkxpwv = source.read_beside("MODEL_Data_Failed_To_Read_HKXPWV", &full, bytes).or(files.hkxpwv);
            }
            if has_grass(game) && full.contains(".grass") && is_same(pure, name) {
                files.grass = source.read_beside("MODEL_Data_Failed_To_Read_GRASS", &full, bytes).or(files.grass);
            }
            // An object has one. That of a map piece isn't in its binder
            if game == ProjectType::SDT && full.contains(".edge") {
                files.edge = source.read_beside("MODEL_Data_Failed_To_Read_EDGE", &full, bytes).or(files.edge);
            }
            if full.ends_with(".acb") && files.acb.is_none() && has_acb(container, &models, name) {
                files.acb = source.read_beside("MODEL_Data_Failed_To_Read_ACB", &full, bytes);
            }
        }
        files.collision = read_asset_collision(source, container, name).or(files.collision);
        files.edge = read_map_edge(source, container, name).or(files.edge);
        Ok(files)
    }
}

impl ModelFiles {
    fn only(name: String, model: ModelFile, file: Option<String>) -> Self {
        Self {
            name,
            model,
            file,
            clm2: None,
            hkxpwv: None,
            edge: None,
            grass: None,
            acb: None,
            collision: None,
            edge_placements: None,
        }
    }
}

fn no_model(name: &str) -> AppError {
    AppError::not_found(format!("There is no model \"{name}\" in the file"))
}

/// The model by its name, and the name of its file in the binder. Of two with the name it is the last one, as in C#.
fn find_model(source: &Source, binder: &ModelBinder, name: &str) -> Result<Option<(ModelFile, String)>> {
    let files = binder.files();
    let read = |file: &BinderFile| {
        let model = source.model(name_of(file), &file.bytes)?;
        Ok((model, name_of(file).to_owned()))
    };
    let is_it =
        |file: &&BinderFile| is_model(&name_of(file).to_lowercase()) && is_same(pure_file_name(name_of(file)), name);
    let mut failure = None;
    for file in files.iter().rev().filter(is_it) {
        match read(file) {
            Ok(model) => return Ok(Some(model)),
            Err(error) => failure = failure.or(Some(error)),
        }
    }
    match failure {
        Some(error) => Err(error),
        // Demon's Souls: `am_f_0000_l` holds `AM_F_0000.flver`
        None => only_flver_file(files).map(|index| read(&files[index])).transpose(),
    }
}

/// Only the model, as the game has it (`ModelWrapper.ReadVanillaFlver`). `None` when the game has no such file. Of two with
/// the name it is the one that a load takes; C# takes the other one here.
pub fn read_vanilla(source: &Source, container: &ModelContainer, name: &str) -> Result<Option<ModelFile>> {
    let fs = source.model.files.vanilla();
    Ok(if container.form == FileForm::Loose {
        fs.try_read(&container.path)?.map(|data| source.model(name, &data)).transpose()?
    } else {
        match ModelBinder::read(fs, &container.path, &source.reading()?)? {
            Some(binder) => find_model(source, &binder, name)?.map(|(model, _)| model),
            None => None,
        }
    })
}

/// Only the model, from the project's files, with its own name. For tools that look at many without opening them.
pub fn read_flver(source: &Source, container: &ModelContainer, name: &str) -> Result<(String, Flver2)> {
    if container.form == FileForm::Loose {
        let model = source.model(name, &source.model.files.fs().read(&container.path)?)?;
        return Ok((container.name.clone(), model.flver));
    }
    let binder = read_binder(source, &container.path)?;
    let (model, file) = find_model(source, &binder, name)?.ok_or_else(|| no_model(name))?;
    Ok((pure_file_name(&file).to_owned(), model.flver))
}

/// All models of a file, one after the other, with their own names. `is_wanted` is asked for each before it is read, and `each` gets
/// what was read, until it gives an error.
pub fn read_flvers(
    source: &Source,
    container: &ModelContainer,
    is_wanted: impl Fn(&str) -> bool,
    mut each: impl FnMut(&str, Result<Flver2>) -> Result<()>,
) -> Result<()> {
    if container.form == FileForm::Loose {
        let name = &*container.name;
        return if is_wanted(name) {
            each(name, read_flver(source, container, name).map(|(_, model)| model))
        } else {
            Ok(())
        };
    }
    let binder = read_binder(source, &container.path)?;
    for name in names(&binder).iter().filter(|name| is_wanted(name)) {
        let model =
            find_model(source, &binder, name).and_then(|model| Ok(model.ok_or_else(|| no_model(name))?.0.flver));
        each(name, model)?;
    }
    Ok(())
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

pub(crate) fn read_collision(source: &Source, name: &str, binder: Option<String>, bytes: &[u8]) -> Collision {
    let read = || {
        let profile = HavokProfile::from_game(source.game().folder())?;
        let data = source.reading().ok()?.plain(bytes).ok()?;
        HavokDocument::read(&data, profile, None).ok()
    };
    Collision {
        name: name.to_owned(),
        binder,
        document: read().map(Arc::new),
        digest: crate::collision::save::digest(bytes),
    }
}

/// An asset's collision is in two binders beside its own, one for each level of detail, with an entry for each model.
fn read_asset_collision(source: &Source, container: &ModelContainer, name: &str) -> Option<Collision> {
    if !container.has_end(".geombnd.dcx") {
        return None;
    }
    let suffixes = match source.settings.viewport.CurrentHavokCollisionType {
        HavokCollisionType::High => ["h", "l"],
        _ => ["l", "h"],
    };
    let read = |suffix: &str| {
        let binder_name = format!("{}_{suffix}", container.name);
        let path = container.path.parent().join(&format!("{binder_name}.geomhkxbnd.dcx")).ok()?;
        let read = source.reading();
        let read = read.and_then(|reading| ModelBinder::read(source.model.files.fs(), &path, &reading));
        let binder = source.note("MODEL_Data_Failed_To_Read_Binder_File", path.as_str(), read)??;
        let entry = format!("{name}_{suffix}");
        let file = binder.files().iter().find(|file| is_same(pure_file_name(name_of(file)), &entry))?;
        Some(read_collision(source, pure_file_name(name_of(file)), Some(binder_name), &file.bytes))
    };
    suffixes.into_iter().find_map(read)
}

/// Sekiro: a map keeps the EDGE file of each collision, under the number that the map piece has too.
fn read_map_edge(source: &Source, container: &ModelContainer, name: &str) -> Option<FileRead<Edge>> {
    let map = map_of_piece(source, container)?;
    let path = |extension| VfsPath::new(&format!("/map/{map}/{map}.{extension}")).ok();
    let (header, data) = (path("edgebhd")?, path("edgebdt")?);
    let read = source.reading();
    let read = read.and_then(|reading| ModelBinder::read_pair(source.model.files.fs(), &header, &data, &reading));
    let binder = source.note("MODEL_Data_Failed_To_Read_EDGE", header.as_str(), read)??;
    // `m11_00_00_00_000200.edge.dcx`
    let is_it = |file: &str| {
        let file = file.rsplit('\\').next().unwrap_or_default();
        file.split('.').next().is_some_and(|stem| is_same(stem, name)) && file.to_lowercase().contains(".edge")
    };
    let file = binder.files().iter().find(|file| is_it(name_of(file)))?;
    let edge = source.read_beside("MODEL_Data_Failed_To_Read_EDGE", header.as_str(), &file.bytes)?;
    Some(FileRead { file: None, ..edge })
}

fn map_of_piece<'a>(source: &Source, container: &'a ModelContainer) -> Option<&'a str> {
    let map = container.map.as_deref().filter(|map| !map.is_empty())?;
    (source.game() == ProjectType::SDT && container.has_end(".mapbnd.dcx")).then_some(map)
}

/// Where the collision with the EDGE file of a map piece is. It is in the MSB, which takes a while to read, so only views ask.
pub(super) fn read_edge_placements(source: &Source, container: &ModelContainer, name: &str) -> Vec<EdgePlacement> {
    let Some(map) = map_of_piece(source, container) else { return Vec::new() };
    let number = name.rsplit('_').next().unwrap_or(name);
    let placements = edge_placements(source, map, number);
    source.note("MODEL_Data_Failed_To_Read_Edge_Placement", map, placements).unwrap_or_default()
}

/// Every map piece `m<number>` of a map with the first collision `h<number>`. The collision has the points of the EDGE file,
/// and the two are rarely placed alike.
fn edge_placements(source: &Source, map: &str, number: &str) -> Result<Vec<EdgePlacement>> {
    let maps = source.model.locator.list(FileKind::Maps);
    let Some(entry) = maps.iter().find(|entry| entry.name == map) else { return Ok(Vec::new()) };
    let Some(data) = source.model.files.fs().try_read(&entry.path)? else { return Ok(Vec::new()) };
    let (map, _) = source.reading()?.file::<sdt::MapFile>(&data)?;
    Ok(placements(&map, number))
}

fn placements(map: &sdt::MapFile, number: &str) -> Vec<EdgePlacement> {
    let is_of = |part: &Part, kind: char| {
        part.model_name.as_deref().is_some_and(|model| is_same(model, &format!("{kind}{number}")))
    };
    let parts = &map.parts.entries;
    let mut collisions = parts.iter().filter(|part| matches!(part.data, PartData::Collision(_)));
    let Some(collision) = collisions.find(|part| is_of(part, 'h')) else { return Vec::new() };
    let world = world_of(collision);
    let pieces = parts.iter().filter(|part| matches!(part.data, PartData::MapPiece(_)) && is_of(part, 'm'));
    pieces
        .filter_map(|piece| {
            let to_model = world * world_of(piece).invert()?;
            Some(EdgePlacement { map_piece: piece.name.clone(), collision: collision.name.clone(), to_model })
        })
        .collect()
}

/// Where a part is in the map (`GetPartWorld`).
fn world_of(part: &Part) -> Matrix4x4 {
    let angle = |axis, degrees: f32| Quaternion::from_axis_angle(axis, degrees * PI / 180.0);
    let turn = |x, y, z| Vector3::new(x, y, z);
    let rotation = angle(turn(0.0, 1.0, 0.0), part.rotation.y)
        * angle(turn(0.0, 0.0, 1.0), part.rotation.z)
        * angle(turn(1.0, 0.0, 0.0), part.rotation.x);
    let scale = if part.scale == Vector3::ZERO { Vector3::ONE } else { part.scale };
    Matrix4x4::from_scale(scale) * Matrix4x4::from_quaternion(rotation) * Matrix4x4::from_translation(part.position)
}
