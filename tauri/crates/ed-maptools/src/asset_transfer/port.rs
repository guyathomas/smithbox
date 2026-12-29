//! Copies of map pieces under a new name in the folder of another map (`MapPiecePort.cs`).

use std::collections::HashSet;

use ed_material::containers::Containers;
use ed_preview::composition::model_choices::map_piece_model;
use sb_contract::{AppError, ErrorCode, Project, ProjectType, Result, TaskContext};
use sb_core::app_host::text;
use sb_edit::PendingFile;
use sb_io::encoding::to_lower_invariant;
use sb_project::locators::asset_map_id;
use sb_project::locators::models::map_piece;
use sb_project::project_model::{FileData, FileEntry, FileKind, ProjectModel};
use sb_project::vfs::{NewProjectFile, ProjectFiles, Text, VfsPath};
use sb_settings::{Localization, Settings};

use super::names::{can_port, split, target_stem, PieceName};
use super::rename::{rename, NewNames};

/// What a map piece is copied from and to. The number can still be changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The map whose folder it is in.
    pub source_folder: String,
    pub source_stem: String,
    pub source: VfsPath,
    pub name: PieceName,
    pub target_folder: String,
    pub number: String,
}

/// The file that a plan makes.
#[derive(Debug, Clone)]
pub struct NewPiece {
    pub plan: Plan,
    pub path: VfsPath,
    pub stem: String,
    /// What the map calls it.
    pub model_name: String,
}

/// What a user is told when something can't be done.
pub type Told<T> = std::result::Result<T, String>;

/// The map pieces in the folder of a map.
fn in_folder<'a>(model: &'a ProjectModel, folder: &str) -> impl Iterator<Item = &'a FileEntry> {
    let end = to_lower_invariant(&format!("/{folder}"));
    let files = model.locator.list(FileKind::MapPieces).iter();
    files.filter(move |file| to_lower_invariant(file.folder()).trim_end_matches('/').ends_with(&end))
}

/// The file of a map piece: the one that the viewport shows, or a copy beside it, as Demon's Souls and Bloodborne have
/// `.flver` and `.flver.dcx`.
pub fn source_path(model: &ProjectModel, folder: &str, stem: &str) -> Option<VfsPath> {
    let expected = map_piece(model, folder, stem).container(model);
    let files: Vec<_> = in_folder(model, folder).filter(|file| file.name.eq_ignore_ascii_case(stem)).collect();
    let shown = files.iter().find(|file| Some(&file.path) == expected.as_ref());
    let found = shown.or_else(|| files.iter().find(|file| file.path.has_extension("dcx"))).or(files.first());
    found.map(|file| file.path.clone()).or(expected)
}

// In DS2 the model locator resolves every piece to the map's shared BXF header.
// It remains a valid scan input, but must never be copied as an individual model.
fn port_game(model: &ProjectModel, words: &Localization) -> Told<ProjectType> {
    let game = model.descriptor.project_type;
    if !can_port(game) {
        return Err(words.get("MAP_PartTransfer_No_Map_Pieces").to_owned());
    }
    Ok(game)
}

/// Gives a map piece the first number from its own that is free in the target map. `reserved` has the names, in lower case, that
/// others get at the same time.
pub fn plan(
    model: &ProjectModel,
    words: &Localization,
    (folder, stem): (&str, &str),
    target_map: &str,
    reserved: &mut HashSet<String>,
) -> Told<Plan> {
    let game = port_game(model, words)?;
    let no_path = || words.format("MAP_MapPiecePort_Error_Path", &[&stem]);
    let name = split(game, stem).ok_or_else(|| words.format("MAP_MapPiecePort_Unknown_Name", &[&stem]))?;
    let target_folder = asset_map_id(model, target_map).ok_or_else(no_path)?;
    let source = source_path(model, folder, stem).ok_or_else(no_path)?;
    let mut taken: HashSet<_> = in_folder(model, &target_folder).map(|file| to_lower_invariant(&file.name)).collect();
    taken.extend(reserved.iter().cloned());
    let digits = name.number.len();
    let count = 10_u32.pow(digits as u32);
    let first: u32 = name.number.parse().unwrap_or_default();
    let numbers = (0..count).map(|index| format!("{:0digits$}", (first + index) % count));
    let mut free =
        numbers.map(|number| (to_lower_invariant(&target_stem(game, &name, &target_folder, &number)), number));
    let (stem_of_it, number) = free
        .find(|(stem, _)| !taken.contains(stem))
        .ok_or_else(|| words.format("MAP_MapPiecePort_No_Free_Number", &[&target_folder]))?;
    reserved.insert(stem_of_it);
    Ok(Plan { source_folder: folder.to_owned(), source_stem: stem.to_owned(), source, name, target_folder, number })
}

/// A number that the user typed, or why it can't be one.
pub fn with_number(model: &ProjectModel, words: &Localization, mut plan: Plan, number: &str) -> Told<Plan> {
    let digits = plan.name.number.len();
    if number.len() != digits || !number.bytes().all(|c| c.is_ascii_digit()) {
        return Err(words.format("MAP_MapPiecePort_Invalid_Number", &[&digits]));
    }
    number.clone_into(&mut plan.number);
    let stem = plan.stem(model);
    if in_folder(model, &plan.target_folder).any(|file| file.name.eq_ignore_ascii_case(&stem)) {
        return Err(words.format("MAP_MapPiecePort_Number_Used", &[&stem]));
    }
    Ok(plan)
}

impl Plan {
    /// The name of the new file.
    pub fn stem(&self, model: &ProjectModel) -> String {
        target_stem(model.descriptor.project_type, &self.name, &self.target_folder, &self.number)
    }

    pub fn model_name(&self, model: &ProjectModel) -> String {
        map_piece_model(model.descriptor.project_type, &self.target_folder, &self.stem(model))
    }

    /// Where the new file goes: beside those that the viewport shows, with the extensions of the source.
    pub fn prepare(self, model: &ProjectModel, words: &Localization) -> Told<NewPiece> {
        port_game(model, words)?;
        let stem = self.stem(model);
        let no_path = || words.format("MAP_MapPiecePort_Error_Path", &[&stem]);
        let shown = map_piece(model, &self.target_folder, &stem).container(model).ok_or_else(no_path)?;
        let extensions = self.source.file_name().split_once('.').map_or(String::new(), |(_, all)| format!(".{all}"));
        let path = shown.parent().join(&format!("{stem}{extensions}")).map_err(|_| no_path())?;
        if model.files.fs().exists(&path) {
            return Err(words.format("MAP_MapPiecePort_Error_Exists", &[&path.as_str()]));
        }
        Ok(NewPiece { model_name: self.model_name(model), path, stem, plan: self })
    }
}

/// Writes new map pieces into the project. Gives what went wrong for each: nothing for those that were written.
pub fn write(cx: &TaskContext, pieces: &[NewPiece]) -> Result<Vec<Option<String>>> {
    if pieces.is_empty() {
        return Ok(Vec::new());
    }
    let words = cx.shared().get::<Localization>();
    let game =
        cx.read(|project| port_game(project.parts.get::<ProjectModel>()?, &words).map_err(AppError::unsupported))?;
    let files = pieces.to_vec();
    let report = sb_edit::save(cx, move |project| {
        let containers = Containers::new(game, &project.shared.get::<Settings>())?;
        Ok(files.into_iter().map(|piece| pending(project, piece, containers)).collect())
    });
    let failed = match report {
        Ok(report) => report.failed.into_iter().map(|file| (file.name, file.error)).collect(),
        Err(error) if error.code == ErrorCode::Cancelled => return Err(error),
        // Nothing was written
        Err(error) => pieces.iter().map(|piece| (piece.path.to_string(), error.clone())).collect::<Vec<_>>(),
    };
    let error_of = |piece: &NewPiece| {
        let (path, error) = failed.iter().find(|(path, _)| path == piece.path.as_str())?;
        Some(words.format("MAP_MapPiecePort_Error_Write", &[path, &error.message]))
    };
    Ok(pieces.iter().map(error_of).collect())
}

impl NewPiece {
    fn bytes(&self, files: &ProjectFiles, containers: &Containers, text: &Text) -> Result<Vec<u8>> {
        let source = &self.plan.source;
        let data = files.fs().try_read(source)?.ok_or_else(|| files.fs().missing(source))?;
        let names = NewNames {
            stem: (&self.plan.source_stem, &self.stem),
            map: (&self.plan.source_folder, &self.plan.target_folder),
        };
        rename(&data, &names, containers, text)
    }

    /// Stage outside the project lock. The part transfer will publish the files
    /// only after both maps and the chosen model numbers have been rechecked.
    pub(super) fn stage(
        &self,
        cx: &TaskContext,
        files: &ProjectFiles,
        containers: &Containers,
    ) -> Result<(NewProjectFile, FileEntry)> {
        let bytes = self.bytes(files, containers, &text(cx.shared()))?;
        cx.check()?;
        Ok((files.stage_new(&self.path, &bytes)?, entry(&self.path, &self.stem)))
    }
}

fn pending(project: &Project, piece: NewPiece, containers: Containers) -> PendingFile {
    let words = project.shared.get::<Localization>();
    let text = text(&project.shared);
    let paths = vec![piece.path.clone(), piece.plan.source.clone()];
    let entry = entry(&piece.path, &piece.stem);
    let log = words.format("MAP_MapPiecePort_Log_Written", &[&piece.plan.source.as_str(), &piece.path.as_str()]);
    let write = move |files: &sb_edit::SaveFiles| {
        files.write_new(&piece.path, &piece.bytes(files.files(), &containers, &text)?)
    };
    PendingFile::new(paths[0].to_string(), Vec::new(), paths, write).on_saved(move |project| {
        match crate::transfer::register_piece(project, entry) {
            Ok(()) => tracing::info!("{log}"),
            Err(error) => tracing::warn!("{error}"),
        }
    })
}

fn entry(path: &VfsPath, stem: &str) -> FileEntry {
    let extension = path.file_name().split_once('.').map_or("", |(_, extensions)| extensions);
    let extension = to_lower_invariant(extension);
    FileEntry::from(FileData {
        path: path.clone(),
        name: stem.to_owned(),
        extension: extension.strip_suffix(".dcx").unwrap_or(&extension).into(),
        archive: "".into(),
        is_added: true,
    })
}
