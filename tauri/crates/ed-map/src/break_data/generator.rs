use std::sync::Arc;

use sb_containers::DcxType;
use sb_contract::{AppError, FailedFile, InFile, Part, ProjectType, Result, TaskContext};
use sb_edit::Edit;
use sb_fields::{FieldPath, Step};
use sb_io::SoulsFile;
use sb_mapfiles::{BreakGeom, BreakObj, BreakObj2};
use sb_maps::read::{find_map, maps, read_options, MapEntry, MapFile, MapInfo, MapReader};
use sb_project::project_model::{compress_for_save, FileEntry, FileKind, ProjectModel};
use sb_project::vfs::{Text, VfsPath, WriteOptions};
use sb_settings::{Localization, Settings};
use serde::Serialize;
use ts_rs::TS;

use super::builder::{break_geom, break_obj, break_obj2, BreakPart, Counts, Vanilla, LODS};
use super::templates::TemplateLibrary;
use crate::session::MapSession;

/// What a project knows of the break data of its game. Read when somebody asks for the first time, since Elden Ring has
/// thousands of files.
#[derive(Debug, Default)]
pub struct BreakTemplates(Option<Arc<Templates>>);

impl Part for BreakTemplates {}

#[derive(Debug)]
struct Templates {
    library: TemplateLibrary,
    /// That of the first file of the game. New files get it.
    compression: DcxType,
}

/// What [`generate`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
pub struct BreakDataReport {
    /// The maps of which a file was written.
    pub written: Vec<String>,
    /// How many were looked at.
    pub maps: usize,
    pub failed: Vec<FailedFile>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    BreakObj,
    BreakObj2,
    BreakGeom,
}

fn format_of(game: ProjectType) -> Option<Format> {
    use ProjectType::{BB, DES, DS1, DS1R, DS2, DS2S, DS3, ER, NR};
    match game {
        DES | DS1 | DS1R | BB | DS3 => Some(Format::BreakObj),
        DS2 | DS2S => Some(Format::BreakObj2),
        ER | NR => Some(Format::BreakGeom),
        _ => None,
    }
}

/// Whether a game has break data.
pub fn can_generate(game: ProjectType) -> bool {
    format_of(game).is_some()
}

/// Writes the break data of maps as they are saved (`BreakDataGenerator`). Files that wouldn't change aren't written.
/// `None` is for all maps of the project.
pub fn generate(cx: &TaskContext, names: Option<&[String]>) -> Result<BreakDataReport> {
    let (model, settings, known) = cx.read(|project| {
        let known = project.parts.get::<BreakTemplates>()?.0.clone();
        Ok((project.parts.get::<ProjectModel>()?.clone(), project.shared.get::<Settings>(), known))
    })?;
    let format = format_of(model.descriptor.project_type)
        .ok_or_else(|| AppError::unsupported("The maps of this game have no break data"))?;
    let words = cx.shared().get::<Localization>();
    let mut report = BreakDataReport::default();
    let names = match names {
        Some(names) => names.to_vec(),
        None => maps(&model).into_iter().map(|map| map.name).collect(),
    };
    if names.is_empty() {
        tracing::info!("{}", words.format("MAP_Break_Data_No_Maps", &[]));
        return Ok(report);
    }

    let text = sb_core::app_host::text(cx.shared());
    let files = Files {
        format,
        maps: MapReader::new(&model, &settings, &text),
        options: read_options(model.descriptor.project_type, &settings),
        model,
        write: WriteOptions {
            prev: settings.project.Project_Enable_Backup_Saves,
            backup: settings.project.Project_Enable_Comprehensive_Backups,
        },
        text,
    };
    let templates = match known {
        Some(templates) => templates,
        None => {
            tracing::info!("{}", words.format("MAP_Break_Data_Building_Templates", &[]));
            let templates = Arc::new(files.templates(&cx.part(0.0, 0.5), &words)?);
            cx.edit(|project| {
                project.parts.get_mut::<BreakTemplates>()?.0 = Some(templates.clone());
                Ok(())
            })?;
            templates
        }
    };

    let cx = cx.part(0.5, 1.0);
    report.maps = names.len();
    for (done, name) in names.iter().enumerate() {
        cx.progress(done, names.len())?;
        if is_unsaved(&cx, name)? {
            warn(&mut report, words.format("MAP_Break_Data_Unsaved_Map", &[name]));
        }
        match files.generate(name, &templates) {
            Ok(Outcome::NoMap) => warn(&mut report, words.format("MAP_Break_Data_No_MSB", &[name])),
            Ok(Outcome::Same) => {}
            Ok(Outcome::Written(Counts { kept, added })) => {
                tracing::info!("{}", words.format("MAP_Break_Data_Map_PASS", &[name, &kept, &added]));
                report.written.push(name.clone());
            }
            Err(error) => {
                tracing::error!("{} {error}", words.format("MAP_Break_Data_Map_FAIL", &[name]));
                report.failed.push(FailedFile { name: name.clone(), error });
            }
        }
    }
    tracing::info!("{}", words.format("MAP_Break_Data_Generated", &[&report.written.len(), &names.len()]));
    Ok(report)
}

fn warn(report: &mut BreakDataReport, message: String) {
    tracing::warn!("{message}");
    report.warnings.push(message);
}

/// The break data is made from the file, so what the user hasn't saved isn't in it.
fn is_unsaved(cx: &TaskContext, map: &str) -> Result<bool> {
    cx.read(|project| {
        let open = project.parts.get::<MapSession>()?.find(map);
        Ok(open.is_some_and(|map| project.documents().is_unsaved(map.id())))
    })
}

enum Outcome {
    NoMap,
    Same,
    Written(Counts),
}

/// Reads and writes the files of a project, without holding it.
struct Files {
    format: Format,
    model: ProjectModel,
    maps: MapReader,
    options: sb_containers::ReadOptions,
    write: WriteOptions,
    text: Text,
}

impl Files {
    // ---- Templates ----

    fn templates(&self, cx: &TaskContext, words: &Localization) -> Result<Templates> {
        let vanilla = self.model.files.vanilla();
        let mut entries: Vec<_> = self.entries().iter().filter(|entry| vanilla.exists(&entry.path)).collect();
        // The first instance of a model is its template
        entries.sort_by_cached_key(|entry| entry.path.as_str().to_ascii_uppercase());
        let (mut library, mut compression) = (TemplateLibrary::default(), None);
        for (done, entry) in entries.iter().enumerate() {
            cx.progress(done, entries.len())?;
            if let Err(error) = self.add_template(entry, &mut library, &mut compression) {
                // Bloodborne's chalice dungeons have a layout of their own, which nobody can read
                let words = words.format("MAP_Break_Data_Template_Skipped", &[&entry.path.as_str(), &error.message]);
                tracing::warn!("{words}");
            }
        }
        let default = if self.format == Format::BreakGeom { DcxType::DcxKrak } else { DcxType::None };
        Ok(Templates { library, compression: compression.unwrap_or(default) })
    }

    fn add_template(
        &self,
        entry: &FileEntry,
        library: &mut TemplateLibrary,
        compression: &mut Option<DcxType>,
    ) -> Result<()> {
        let data = self.model.files.vanilla().read(&entry.path)?;
        let (data, used) = self.unpack(&data)?;
        compression.get_or_insert(used);
        if self.format == Format::BreakGeom {
            library.add_break_geom(lod_of(entry), BreakGeom::from_bytes(&data)?);
            return Ok(());
        }
        let Some(parts) = self.vanilla_parts(&entry.name)? else { return Ok(()) };
        if self.format == Format::BreakObj {
            library.add_break_obj(&parts, BreakObj::from_bytes(&data)?);
        } else {
            library.add_break_obj2(&parts, BreakObj2::from_bytes(&data)?);
        }
        Ok(())
    }

    // ---- Maps ----

    fn generate(&self, name: &str, templates: &Templates) -> Result<Outcome> {
        let map = find_map(&self.model, name);
        let Some(map) = map.filter(|map| self.model.files.fs().exists(&map.path)) else { return Ok(Outcome::NoMap) };
        if self.is_as_in_game(&map, templates)? {
            return Ok(Outcome::Same);
        }
        let parts = parts_of(self.maps.read(&map)?);
        let vanilla_parts = self.vanilla_parts(name)?;
        let vanilla_parts = vanilla_parts.as_deref();
        let library = &templates.library;
        let (data, counts): ([Option<Vec<u8>>; LODS], Counts) = match self.format {
            Format::BreakObj => {
                let file = self.vanilla_file::<BreakObj>(name, 0, templates)?;
                let vanilla = Vanilla { parts: vanilla_parts, file: file.as_ref() };
                let (file, counts) = break_obj(&parts, vanilla, library);
                ([Some(file.to_bytes()?), None, None], counts)
            }
            Format::BreakObj2 => {
                let file = self.vanilla_file::<BreakObj2>(name, 0, templates)?;
                let vanilla = Vanilla { parts: vanilla_parts, file: file.as_ref() };
                let (file, counts) = break_obj2(&parts, vanilla, library);
                ([Some(file.to_bytes()?), None, None], counts)
            }
            Format::BreakGeom => {
                let mut files: [Option<BreakGeom>; LODS] = Default::default();
                for (lod, file) in files.iter_mut().enumerate() {
                    *file = self.vanilla_file(name, lod, templates)?;
                }
                let (files, counts) =
                    break_geom(name, &parts, Vanilla { parts: vanilla_parts, file: &files }, library)?;
                let mut data: [Option<Vec<u8>>; LODS] = Default::default();
                for (data, file) in data.iter_mut().zip(files) {
                    *data = file.map(|file| file.to_bytes()).transpose()?;
                }
                (data, counts)
            }
        };
        let mut is_written = false;
        for (lod, data) in data.into_iter().enumerate() {
            if let Some(data) = data {
                let path = self.path(name, lod, templates.compression)?;
                is_written |= self.write_if_changed(&path, data, templates.compression).in_file(path.as_str())?;
            }
        }
        Ok(if is_written { Outcome::Written(counts) } else { Outcome::Same })
    }

    /// Whether neither the map nor its break data is in the project. The game's files are right then, and there is no
    /// need to read the map.
    fn is_as_in_game(&self, map: &MapInfo, templates: &Templates) -> Result<bool> {
        let files = &self.model.files;
        for lod in 0..self.lods() {
            if files.project().exists(&self.path(&map.name, lod, templates.compression)?) {
                return Ok(false);
            }
        }
        Ok(files.vanilla().exists(&map.path) && !files.project().exists(&map.path))
    }

    /// The objects of the game's map, or `None` when it has no such map.
    fn vanilla_parts(&self, name: &str) -> Result<Option<Vec<BreakPart>>> {
        let map = find_map(&self.model, name).filter(|map| self.model.files.vanilla().exists(&map.path));
        map.map(|map| self.maps.read_vanilla(&map).map(parts_of)).transpose()
    }

    /// One that can't be read is an error, since it must not be replaced by one that was made without it.
    fn vanilla_file<F: SoulsFile>(&self, name: &str, lod: usize, templates: &Templates) -> Result<Option<F>> {
        let path = self.path(name, lod, templates.compression)?;
        let Some(data) = self.model.files.vanilla().try_read(&path)? else { return Ok(None) };
        let read = || F::from_bytes(&self.unpack(&data)?.0).map_err(AppError::from);
        read().in_file(path.as_str()).map(Some)
    }

    // ---- Files ----

    fn entries(&self) -> &[FileEntry] {
        self.model.locator.list(FileKind::BreakData)
    }

    fn lods(&self) -> usize {
        if self.format == Format::BreakGeom {
            LODS
        } else {
            1
        }
    }

    /// That of the file which the game or the project has, or where a new one goes.
    fn path(&self, map: &str, lod: usize, compression: DcxType) -> Result<VfsPath> {
        let name = match self.format {
            Format::BreakGeom => format!("{map}_lod{lod}"),
            _ => map.to_owned(),
        };
        let known = self.entries().iter().find(|entry| entry.name == name && lod_of(entry) == lod);
        if let Some(entry) = known {
            return Ok(entry.path.clone());
        }
        VfsPath::new(&match self.format {
            Format::BreakGeom => format!("/map/breakgeom/lod{lod}/{name}.breakgeom.dcx"),
            Format::BreakObj2 => format!("/breakobj/{name}.breakobj"),
            Format::BreakObj if compression == DcxType::None => format!("/map/breakobj/{name}.breakobj"),
            Format::BreakObj => format!("/map/breakobj/{name}.breakobj.dcx"),
        })
    }

    fn unpack(&self, data: &[u8]) -> Result<(Vec<u8>, DcxType)> {
        if sb_containers::is_dcx(data) {
            return Ok(sb_containers::decompress_with(data, &self.options)?);
        }
        Ok((data.to_vec(), DcxType::None))
    }

    fn write_if_changed(&self, path: &VfsPath, data: Vec<u8>, compression: DcxType) -> Result<bool> {
        let files = &self.model.files;
        if let Some(current) = files.fs().try_read(path)? {
            if self.unpack(&current)?.0 == data {
                return Ok(false);
            }
        }
        let compression = if path.has_extension("dcx") { compression } else { DcxType::None };
        files.write(path, &compress_for_save(data, compression, &self.text)?, &self.write)?;
        Ok(true)
    }
}

/// `/map/breakgeom/lod1/...`
fn lod_of(entry: &FileEntry) -> usize {
    let folder = entry.folder().to_ascii_lowercase();
    (1..LODS).find(|lod| folder.ends_with(&format!("lod{lod}"))).unwrap_or_default()
}

/// The objects or assets of a map, in its order.
fn parts_of(mut map: MapFile) -> Vec<BreakPart> {
    let parts = map.take_entries().parts.into_iter();
    parts.filter(|part| matches!(part.kind().name, "Object" | "Asset")).map(|part| break_part(part.as_ref())).collect()
}

fn break_part(part: &dyn MapEntry) -> BreakPart {
    let value = |name: &str| FieldPath::from(vec![Step::Field(name.to_owned())]).get(part).ok();
    // The objects of Bloodborne have an `InstanceID` too, which its break data doesn't know
    let id = value(if part.kind().name == "Asset" { "InstanceID" } else { "ObjectInstanceID" });
    BreakPart {
        name: part.name().to_owned(),
        model: value("ModelName").and_then(|model| model.as_str().map(str::to_owned)).unwrap_or_default(),
        id: id.and_then(|id| id.as_integer()).unwrap_or_default() as i32,
    }
}
