//! Writes the project's params (`ParamBank.SaveParameters_*`). A binder is read again and only the params in it are
//! replaced, so that what couldn't be loaded or isn't a param stays.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;
use sb_containers::binder::Format;
use sb_containers::{BinderFile, Bnd4, DcxType, Game, ReadOptions};
use sb_contract::{AppError, DocId, Project, ProjectType, Result, SaveScope};
use sb_edit::{Edit, PendingFile, SaveFiles};
use sb_io::encoding::to_lower_invariant;
use sb_io::SoulsFile;
use sb_params::Param;
use sb_project::project_model::{
    compress_for_save, compression_override, containers_game, is_kraken, read_options, ProjectModel,
};
use sb_project::vfs::{FileSystem, Text, VfsPath, WriteReview};
use sb_settings::{Localization, Settings};
use sha2::{Digest, Sha256};

use super::files::{has_extension, stem, AnyBinder, Kind, MapParam, ParamFile, Role, DES_GAME, DS3_LOOSE};
use super::{names, text_of, Against, ParamBanks, ParamDoc};
use crate::ac_assembly;
use crate::assets::source::in_parallel;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Members {
    params: Selections,
    stays: Selections,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Selections {
    loaded: HashMap<String, [u8; 32]>,
    // Only duplicate names need the original order and membership. Two different
    // entries can become byte-identical after an edit and must stay distinct on undo.
    groups: HashMap<String, Vec<Occurrence>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Occurrence {
    id: i32,
    path: Option<String>,
    role: MemberRole,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MemberRole {
    Skipped([u8; 32]),
    Loaded,
    Copy,
    Other,
}

impl Selections {
    fn read(
        entries: &[BinderFile],
        places: HashMap<String, Vec<usize>>,
        duplicates_only: bool,
        readable: &impl Fn(usize) -> bool,
    ) -> Self {
        let mut records = Self::default();
        for (name, indices) in places {
            if let [index] = indices.as_slice() {
                if !duplicates_only && readable(*index) {
                    records.loaded.insert(name, revision(&entries[*index].bytes));
                }
                continue;
            }
            let selected = indices.iter().copied().find(|index| readable(*index));
            let mut group = Vec::with_capacity(indices.len());
            for index in indices {
                let entry = &entries[index];
                let role = match selected {
                    Some(first) if index == first => {
                        records.loaded.insert(name.clone(), revision(&entry.bytes));
                        MemberRole::Loaded
                    }
                    Some(first) if index > first && entries[first].bytes == entry.bytes => MemberRole::Copy,
                    Some(first) if index > first => MemberRole::Other,
                    _ => MemberRole::Skipped(revision(&entry.bytes)),
                };
                group.push(Occurrence { id: entry.id, path: entry.name.clone(), role });
            }
            records.groups.insert(name, group);
        }
        records
    }

    /// A single entry still accepts a deliberate edit. With duplicates, never switch to a
    /// different copy, or save behind a new entry which could take precedence on reload.
    fn selected(&mut self, name: &str, entries: &[BinderFile], indices: &[usize], replace: bool) -> Option<Vec<usize>> {
        let Some(group) = self.groups.get_mut(name) else {
            let [index] = indices else { return None };
            // Even clean params can need row-size fixes or stripped names. Only normalize
            // our own version and never adopt an externally modified sibling.
            let ours = replace || self.loaded.get(name) == Some(&revision(&entries[*index].bytes));
            return Some(if ours { vec![*index] } else { Vec::new() });
        };
        let loaded = self.loaded.get(name)?;
        if group.len() != indices.len() {
            return None;
        }
        let mut copies = Vec::new();
        for (member, &index) in group.iter_mut().zip(indices) {
            let entry = &entries[index];
            if member.id != entry.id || member.path != entry.name {
                return None;
            }
            match member.role {
                MemberRole::Skipped(hash) if hash != revision(&entry.bytes) => return None,
                MemberRole::Loaded if *loaded != revision(&entry.bytes) => return None,
                MemberRole::Copy if *loaded != revision(&entry.bytes) => member.role = MemberRole::Other,
                MemberRole::Loaded | MemberRole::Copy => copies.push(index),
                MemberRole::Skipped(_) | MemberRole::Other => {}
            }
        }
        Some(copies)
    }

    fn copies(&mut self, name: &str, entries: &[BinderFile], indices: &[usize], replace: bool) -> Result<Vec<usize>> {
        let key = to_lower_invariant(name);
        let Some(copies) = self.selected(&key, entries, indices, replace) else {
            if replace {
                return Err(AppError::conflict(format!(
                    "The copies of {name} in the binder changed. Reload before saving."
                )));
            }
            return Ok(Vec::new());
        };
        Ok(copies)
    }

    /// DS3's loose binder has the packed member paths and no IDs. Keep the original
    /// group size and roles even if another writer added or removed an occurrence.
    fn loose_layout(&mut self, entries: &[BinderFile]) {
        for (name, indices) in places(entries, ".param") {
            let Some(group) = self.groups.get_mut(&name) else { continue };
            if group.len() != indices.len() {
                continue;
            }
            for (member, index) in group.iter_mut().zip(indices) {
                member.id = -1;
                member.path.clone_from(&entries[index].name);
            }
        }
    }
}

/// Independent of undo. A save holds the save turn and shares this record with the loaded bank.
/// The packed and loose DS3 binders can have different bytes for the same param.
/// Each loose DS2 file has its own single-member record, including after reopening the project.
#[derive(Debug, Clone, Default)]
pub(super) struct BinderRevisions(Arc<Mutex<HashMap<VfsPath, Members>>>);

impl BinderRevisions {
    pub(super) fn paths(&self) -> HashSet<VfsPath> {
        self.0.lock().keys().cloned().collect()
    }

    pub(super) fn read(
        &self,
        path: &VfsPath,
        entries: &[BinderFile],
        duplicates_only: bool,
        readable: impl Fn(usize) -> bool,
    ) {
        let params = Selections::read(entries, places(entries, ".param"), duplicates_only, &readable);
        let stays = Selections::read(entries, places(entries, ".stayparam"), duplicates_only, &readable);
        self.saved(path, Members { params, stays });
    }

    fn at(&self, path: &VfsPath) -> Members {
        self.0.lock().get(path).cloned().unwrap_or_default()
    }

    fn knows(&self, path: &VfsPath) -> bool {
        self.0.lock().contains_key(path)
    }

    fn has_duplicates(&self, path: &VfsPath) -> bool {
        self.0
            .lock()
            .get(path)
            .is_some_and(|entries| !entries.params.groups.is_empty() || !entries.stays.groups.is_empty())
    }

    pub(super) fn loose(&self, path: &VfsPath, name: &str, data: &[u8]) {
        let mut members = Members::default();
        members.params.loaded.insert(to_lower_invariant(name), revision(data));
        self.saved(path, members);
    }

    fn for_save(&self, redirected: bool) -> Self {
        // The bytes in an emergency folder never become the live project's last written revision.
        if redirected {
            Self(Arc::new(Mutex::new(self.0.lock().clone())))
        } else {
            self.clone()
        }
    }

    fn saved(&self, path: &VfsPath, members: Members) {
        self.0.lock().insert(path.clone(), members);
    }
}

fn revision(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// The files to save: the designs of Armored Core VI, which are saved with the params, and [`param_files`]. All of them are
/// saved together, whatever the scope is.
pub fn pending_files(project: &Project, _scope: SaveScope) -> Result<Vec<PendingFile>> {
    let mut jobs: Vec<_> = ac_assembly::pending_file(project)?.into_iter().collect();
    jobs.extend(param_files(project)?);
    Ok(jobs)
}

/// The files of the unsaved params. None when nothing is unsaved, unless `ParamEditor_Allow_Unmodified_Save` is on.
fn param_files(project: &Project) -> Result<Vec<PendingFile>> {
    let banks = project.parts.get::<ParamBanks>()?;
    let bank = &banks.primary;
    let settings = project.shared.get::<Settings>();
    let documents = project.documents();
    let model = project.parts.get::<ProjectModel>()?;
    let redirected = model.files.writes_redirected();
    let always = settings.param_editor.ParamEditor_Allow_Unmodified_Save && !redirected;
    let game = model.descriptor.project_type;

    let docs: Vec<Doc> = bank.docs().map(|doc| Doc::new(doc, documents.is_unsaved(doc.id))).collect();
    let stays = bank.stay_params().iter();
    let stays: Vec<_> = stays
        .map(|stay| Stay {
            id: stay.id,
            name: stay.name.clone(),
            data: stay.data().to_vec(),
            is_unsaved: documents.is_unsaved(stay.id),
        })
        .collect();
    let is_unsaved = docs.iter().any(|doc| doc.is_unsaved) || stays.iter().any(|stay| stay.is_unsaved);
    if !is_unsaved && !always && !banks.start_from_vanilla {
        return Ok(Vec::new());
    }

    let text = text_of(project.shared.get::<Localization>());
    let missing = bank.files.iter().filter_map(|file| file.missing);
    let is_stripped = names::are_stripped(game, &settings);
    let containers_game = containers_game(game)?;
    let save = Arc::new(Save {
        bank: bank.name.clone(),
        game: containers_game,
        options: read_options(containers_game, &settings),
        compression: compression_override(game, &settings),
        always,
        from_vanilla: banks.start_from_vanilla,
        members: bank.members.for_save(redirected),
        vanilla: banks.vanilla.members.clone(),
        is_stripped,
        are_names_safe: AtomicBool::new(!is_stripped),
        warnings: Mutex::new(missing.map(|key| text(key, &[&bank.name])).collect()),
        text,
    });

    let mut jobs = Vec::new();
    if is_stripped {
        let params: Vec<_> = docs.iter().map(|doc| (doc.name.clone(), doc.param.clone())).collect();
        let paths = params.iter().map(|(name, _)| names::paths(name)).collect::<Result<Vec<_>>>()?.concat();
        let (save, are_complete) = (save.clone(), bank.has_restored_names);
        let ids = docs.iter().map(|doc| doc.id).collect();
        jobs.push(PendingFile::new("Stripped Row Names", ids, paths, move |files| {
            names::write(files, &params, are_complete)?;
            save.are_names_safe.store(true, Ordering::Relaxed);
            Ok(())
        }));
    }
    let mut of_game = Vec::new();
    let mut by_file: HashMap<usize, Vec<Doc>> = HashMap::new();
    for doc in docs {
        let role = bank.files.get(doc.file).map(|file| file.role);
        match game {
            ProjectType::DS2 | ProjectType::DS2S => of_game.push(doc),
            ProjectType::DS3 if role != Some(Role::Draw) => of_game.push(doc),
            _ => by_file.entry(doc.file).or_default().push(doc),
        }
    }
    let is_due = save.is_regulation_due()
        || of_game.iter().any(|doc| doc.is_unsaved)
        || stays.iter().any(|stay| stay.is_unsaved);
    match game {
        ProjectType::DS2 | ProjectType::DS2S if is_due && !of_game.is_empty() => {
            jobs.push(ds2_job(&save, &bank.files, of_game, &settings)?.on_saved(end_upgrade));
        }
        ProjectType::DS3 if is_due && !(of_game.is_empty() && stays.is_empty()) => {
            let is_loose = settings.param_editor.ParamEditor_Loose_Param_Mode_DS3;
            jobs.push(ds3_job(&save, &bank.files, of_game, stays, is_loose)?.on_saved(end_upgrade));
        }
        _ => {}
    }
    for (index, file) in bank.files.iter().enumerate() {
        let Some(docs) = by_file.remove(&index) else { continue };
        // What the project didn't touch in the smaller files isn't copied into it
        let is_minor = match file.role {
            Role::System | Role::Graphics | Role::Event => true,
            Role::Draw => game == ProjectType::DS3,
            _ => false,
        };
        let is_touched =
            || !is_minor || docs.iter().any(|doc| !banks.changed_rows(doc.id, Against::Vanilla).is_empty());
        let is_upgrade = banks.start_from_vanilla && file.kind == Kind::Regulation;
        if is_upgrade || docs.iter().any(|doc| doc.is_unsaved) || always && is_touched() {
            let job = file_job(&save, file.clone(), docs, game)?;
            jobs.push(if is_upgrade { job.on_saved(end_upgrade) } else { job });
        }
    }
    Ok(jobs)
}

/// Files of single params, which another editor writes together with its own.
pub struct ParamFiles {
    pub docs: Vec<DocId>,
    pub paths: Vec<VfsPath>,
    save: Save,
    params: Vec<Doc>,
}

impl ParamFiles {
    pub fn write(self, files: &SaveFiles) -> Result<()> {
        self.save.begin(files, &self.params)?;
        self.paths.iter().zip(&self.params).try_for_each(|(path, doc)| self.save.write_param(files, path, doc))
    }
}

/// Dark Souls II: the params of a map with what is placed in it, to save them with the map (`WriteDS2Generators`). Each has
/// a file of its own, which wins over the regulation in the game. The names of the rows are always in it.
///
/// Those without changes are left out, unless `always`. `None` when nothing is left.
pub fn map_param_files(project: &Project, map: &str, always: bool) -> Result<Option<ParamFiles>> {
    let bank = &project.parts.get::<ParamBanks>()?.primary;
    let (mut paths, mut params) = (Vec::new(), Vec::new());
    for param in MapParam::ALL {
        let Some(doc) = bank.map_param(param, map) else { continue };
        let is_unsaved = project.documents().is_unsaved(doc.id);
        // One without rows can't be read again. It is refused only when the user took them out
        if is_unsaved || always && !doc.param().rows().is_empty() {
            paths.push(param.path(map)?);
            params.push(Doc::new(doc, is_unsaved));
        }
    }
    if params.is_empty() {
        return Ok(None);
    }
    let settings = project.shared.get::<Settings>();
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let containers_game = containers_game(game)?;
    let save = Save {
        bank: bank.name.clone(),
        game: containers_game,
        options: read_options(containers_game, &settings),
        compression: compression_override(game, &settings),
        always,
        from_vanilla: false,
        members: BinderRevisions::default(), // Single loose files have no binder members.
        vanilla: BinderRevisions::default(),
        is_stripped: false,
        are_names_safe: AtomicBool::new(true),
        warnings: Mutex::new(Vec::new()),
        text: text_of(project.shared.get::<Localization>()),
    };
    Ok(Some(ParamFiles { docs: ids(&params), paths, save, params }))
}

/// A param as it was when the save began.
struct Doc {
    id: DocId,
    name: String,
    param: Arc<Param>,
    file: usize,
    file_type: Option<Option<String>>,
    compression: DcxType,
    is_unsaved: bool,
}

impl Doc {
    fn new(doc: &ParamDoc, is_unsaved: bool) -> Self {
        let origin = doc.origin.clone();
        Self {
            id: doc.id,
            name: doc.name.clone(),
            param: doc.shared().clone(),
            file: origin.file,
            file_type: origin.file_type,
            compression: origin.compression,
            is_unsaved,
        }
    }
}

struct Stay {
    id: DocId,
    name: String,
    data: Vec<u8>,
    is_unsaved: bool,
}

/// What all files of a save are written with.
struct Save {
    bank: String,
    game: Game,
    options: ReadOptions,
    compression: Option<DcxType>,
    /// Also what isn't unsaved.
    always: bool,
    from_vanilla: bool,
    members: BinderRevisions,
    vanilla: BinderRevisions,
    is_stripped: bool,
    /// Nothing is written without names while they are nowhere else.
    are_names_safe: AtomicBool,
    warnings: Mutex<Vec<String>>,
    text: Text,
}

#[derive(PartialEq, Eq)]
enum WriteMode {
    Project,
    Vanilla,
    /// DS3 loose edits are saved separately. Only mirror them into unchanged, loadable
    /// packed entries when a stay param needs Data0.bdt written as well.
    Mirror,
}

impl Save {
    fn is_regulation_due(&self) -> bool {
        self.always || self.from_vanilla
    }

    /// The first step of every job, before it writes anything.
    fn begin(&self, files: &SaveFiles, docs: &[Doc]) -> Result<()> {
        self.warnings.lock().drain(..).for_each(|warning| files.warn(warning));
        for doc in docs {
            let count = doc.param.rows().len();
            // C# writes one without rows, and can't read it again: the size of a row isn't in the file
            if count == 0 {
                return Err(AppError::refused((self.text)("PARAM_Save_No_Rows", &[&doc.name])));
            }
            if count > usize::from(u16::MAX) {
                let (count, most) = (count.to_string(), u16::MAX.to_string());
                return Err(AppError::refused((self.text)("PARAM_Save_Too_Many_Rows", &[&doc.name, &count, &most])));
            }
        }
        match self.are_names_safe.load(Ordering::Relaxed) {
            true => Ok(()),
            false => Err(AppError::refused((self.text)("PARAM_Save_Names_Not_Written", &[]))),
        }
    }

    fn param_bytes(&self, doc: &Doc) -> Result<Vec<u8>> {
        let bytes = if self.is_stripped || doc.file_type.is_some() {
            let mut param = Param::clone(&doc.param);
            if let Some(file_type) = &doc.file_type {
                param.param_type = Some(file_type.clone().unwrap_or_default());
            }
            if self.is_stripped {
                for index in 0..param.rows().len() {
                    if let Some(row) = param.row_mut(index) {
                        row.name = Some(String::new());
                    }
                }
            }
            param.to_bytes()
        } else {
            doc.param.to_bytes()
        };
        bytes.map_err(|error| {
            let error = AppError::from(error);
            AppError { message: format!("{}: {}", doc.name, error.message), ..error }
        })
    }

    /// Replaces the params in a binder. Of entries with the same name it is the first one that can be read, as when loading,
    /// and those that are its copies: nobody knows which one the game takes. C# also replaces the ones that differ. A param
    /// that has changes but no entry would be lost, so that is an error, unless the binder is one of a newer version.
    /// An upgrade or repack starts from vanilla and deliberately replaces every matching member.
    fn replace(&self, entries: &mut [BinderFile], docs: &[&Doc], base: &VfsPath, mode: WriteMode) -> Result<Members> {
        let vanilla = mode == WriteMode::Vanilla;
        let mut members = if vanilla { self.vanilla.at(base) } else { self.members.at(base) };
        let places = places(entries, ".param");
        let mut found = Vec::with_capacity(docs.len());
        for doc in docs {
            let name = to_lower_invariant(&doc.name);
            let edited = doc.is_unsaved && mode == WriteMode::Project;
            match places.get(&name) {
                Some(indices) => {
                    let copies = members.params.copies(&doc.name, entries, indices, vanilla || edited)?;
                    if !copies.is_empty() {
                        found.push((copies, *doc));
                    }
                }
                None if !edited => {}
                None => return Err(AppError::not_found((self.text)("PARAM_Save_Param_Gone", &[&doc.name]))),
            }
        }
        for ((indices, doc), bytes) in found.iter().zip(in_parallel(&found, |(_, doc)| self.param_bytes(doc))) {
            let bytes = bytes?;
            if entries[indices[0]].bytes == bytes && !vanilla && !doc.is_unsaved {
                continue;
            }
            members.params.loaded.insert(to_lower_invariant(&doc.name), revision(&bytes));
            for index in indices {
                entries[*index].bytes.clone_from(&bytes);
            }
        }
        Ok(members)
    }

    /// The compression to write a file with. The user's choice isn't for files that have none: the games read those
    /// from where they don't look for one. An encrypted regulation has none only because the user chose that before.
    fn compression_for(&self, kind: Kind, used: DcxType) -> DcxType {
        let is_free = used != DcxType::None || kind == Kind::Regulation && !matches!(self.game, Game::Ds2 | Game::Ds2s);
        self.compression.filter(|_| is_free).unwrap_or(used)
    }

    fn binder_bytes(&self, binder: &AnyBinder, kind: Kind, used: DcxType) -> Result<Vec<u8>> {
        let compression = self.compression_for(kind, used);
        let data = binder.write(kind, self.game, compression)?;
        // Another program's library did it
        if is_kraken(compression) {
            let (written, _) = AnyBinder::read(&data, kind, self.game, &self.options)?;
            if written.write(Kind::Bnd4, self.game, DcxType::None)?
                != binder.write(Kind::Bnd4, self.game, DcxType::None)?
            {
                return Err(self.damaged());
            }
        }
        Ok(data)
    }

    fn write_param(&self, files: &SaveFiles, path: &VfsPath, doc: &Doc) -> Result<()> {
        files.write(path, &self.loose_bytes(doc)?)
    }

    fn loose_bytes(&self, doc: &Doc) -> Result<Vec<u8>> {
        let plain = self.param_bytes(doc)?;
        let compression = self.compression_for(Kind::Loose, doc.compression);
        compress_for_save(plain, compression, &self.text)
    }

    fn damaged(&self) -> AppError {
        AppError::internal((self.text)("PARAM_Save_Compression_Failed", &[]))
    }

    fn missing(&self, role: Role) -> AppError {
        AppError::not_found((self.text)(role.keys().1, &[&self.bank]))
    }
}

/// The name of a param in a binder, in lower case. `None` for other files.
fn param_name(entry: &BinderFile) -> Option<String> {
    entry.name.as_deref().filter(|name| has_extension(name, ".param")).map(|name| to_lower_invariant(stem(name)))
}

fn places(entries: &[BinderFile], extension: &str) -> HashMap<String, Vec<usize>> {
    let mut places: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, entry) in entries.iter().enumerate() {
        if let Some(name) = entry.name.as_deref().filter(|name| has_extension(name, extension)) {
            places.entry(to_lower_invariant(stem(name))).or_default().push(index);
        }
    }
    places
}

/// For the files that start from the game's when the params were upgraded.
fn end_upgrade(project: &mut Project) {
    if let Ok(banks) = project.parts.get_mut::<ParamBanks>() {
        banks.start_from_vanilla = false;
    }
}

fn ids(docs: &[Doc]) -> Vec<DocId> {
    docs.iter().map(|doc| doc.id).collect()
}

/// A save that needs to record its member selections must return to the editor
/// after approval. Independent replay bypasses the update of the bank's revisions.
fn review_binder(files: &SaveFiles, target: &VfsPath, retry_in_editor: bool) -> Result<WriteReview> {
    if retry_in_editor {
        files.files().review_write(std::slice::from_ref(target))
    } else {
        files.files().review_save(target)
    }
}

/// A file whose params are only in it.
fn file_job(save: &Arc<Save>, file: ParamFile, docs: Vec<Doc>, game: ProjectType) -> Result<PendingFile> {
    let save = save.clone();
    let (name, ids) = (file.path.relative().to_owned(), ids(&docs));
    if game == ProjectType::DES && file.role == Role::Game {
        let paths = DES_GAME.iter().map(|path| VfsPath::new(path)).collect::<Result<Vec<_>>>()?;
        return Ok(PendingFile::new(name, ids, paths.clone(), move |files| {
            save.begin(files, &docs)?;
            save_des(&save, files, &paths, &docs)
        }));
    }
    let paths = [file.path.clone()].into_iter().chain(file.write_to.clone()).collect();
    Ok(PendingFile::new(name, ids, paths, move |files| {
        save.begin(files, &docs)?;
        if file.kind == Kind::Loose {
            return docs.iter().try_for_each(|doc| save.write_param(files, &file.path, doc));
        }
        let project = files.files();
        let is_upgrade = save.from_vanilla && file.kind == Kind::Regulation;
        let fs = if is_upgrade {
            project.vanilla()
        } else if game == ProjectType::DB && file.write_to.is_some() {
            // While recovering an old DB project, the canonical binder from the game would
            // take precedence over the project's old one, losing its unedited members.
            project.project()
        } else {
            project.fs()
        };
        let target = file.write_to.as_ref().unwrap_or(&file.path);
        // Capture the destination before deciding between a project override and its fallback.
        let revisions = if is_upgrade { &save.vanilla } else { &save.members };
        let review =
            review_binder(files, target, revisions.has_duplicates(target) || revisions.has_duplicates(&file.path))?;
        let base = if fs.exists(target) { target } else { &file.path };
        let data = fs.try_read(base)?.ok_or_else(|| save.missing(file.role))?;
        let (mut binder, compression) = AnyBinder::read(&data, file.kind, save.game, &save.options)?;
        let mode = if is_upgrade { WriteMode::Vanilla } else { WriteMode::Project };
        let members = save.replace(binder.files_mut(), &docs.iter().collect::<Vec<_>>(), base, mode)?;
        let data = save.binder_bytes(&binder, file.kind, compression)?;
        files.write_reviewed(review, &[(target, &data)])?;
        save.members.saved(target, members);
        Ok(())
    }))
}

/// Demon's Souls: all variants of the file, since nobody knows which one the game will use.
fn save_des(save: &Save, files: &SaveFiles, paths: &[VfsPath], docs: &[Doc]) -> Result<()> {
    let fs = files.files().fs();
    let duplicates = paths.iter().any(|path| save.members.has_duplicates(path));
    let reviews = paths.iter().map(|path| review_binder(files, path, duplicates)).collect::<Result<Vec<_>>>()?;
    let base = paths.iter().find(|path| fs.exists(path)).ok_or_else(|| save.missing(Role::Game))?;
    let (mut binder, _) = AnyBinder::read(&fs.read(base)?, Kind::Bnd3, save.game, &save.options)?;
    let members = save.replace(binder.files_mut(), &docs.iter().collect::<Vec<_>>(), base, WriteMode::Project)?;
    let packed = save.binder_bytes(&binder, Kind::Bnd3, DcxType::DcxEdge)?;
    let plain = save.binder_bytes(&binder, Kind::Bnd3, DcxType::None)?;
    for ((pair, checks), is_always) in paths.chunks(2).zip(reviews.chunks(2)).zip([false, true]) {
        let ([packed_path, plain_path], [packed_check, plain_check]) = (pair, checks) else { continue };
        let has_plain = fs.exists(plain_path);
        let is_packed_written = is_always || fs.exists(packed_path);
        if is_packed_written {
            files.write_reviewed(packed_check.clone(), &[(packed_path, &packed)])?;
            // A later variant may fail. The next save can start from any variant already
            // published, including a newly created DCX or its automatic plain twin.
            save.members.saved(packed_path, members.clone());
        }
        // One that is there was written with the other. Writing it again would make its backup the new file
        let is_done = has_plain && is_packed_written && sb_containers::is_dcx(&packed);
        if (is_always || has_plain) && !is_done {
            files.write_reviewed(plain_check.clone(), &[(plain_path, &plain)])?;
        }
        if is_always || has_plain {
            save.members.saved(plain_path, members.clone());
        }
    }
    Ok(())
}

/// Dark Souls II: the regulation, and files with one param each, which win over it in the game.
fn ds2_job(save: &Arc<Save>, bank_files: &[ParamFile], docs: Vec<Doc>, settings: &Settings) -> Result<PendingFile> {
    let save = save.clone();
    let regulation = bank_files.iter().position(|file| file.role == Role::Game);
    let regulation = regulation.ok_or_else(|| save.missing(Role::Game))?;
    let path = bank_files[regulation].path.clone();
    let name = path.relative().to_owned();
    let copy = path.with_suffix(".bak")?;
    // Beside each param, where it is when it has a file of its own
    let of_doc = |doc: &Doc| match bank_files.get(doc.file) {
        Some(file) if file.role == Role::Loose => Ok(file.path.clone()),
        _ => VfsPath::new(&format!("Param/{}.param", doc.name)),
    };
    let loose = docs.iter().map(of_doc).collect::<Result<Vec<_>>>()?;
    let paths = [path.clone(), copy.clone()].into_iter().chain(loose.iter().cloned()).collect();
    let is_loose = settings.param_editor.ParamEditor_Loose_Param_Mode_DS2;
    let is_repacked = settings.param_editor.ParamEditor_Repack_Loose_Params_DS2;

    Ok(PendingFile::new(name, ids(&docs), paths, move |files| {
        save.begin(files, &docs)?;
        let fs = files.files().fs();
        let duplicates = save.members.has_duplicates(&path)
            || (save.from_vanilla || !is_loose && is_repacked) && save.vanilla.has_duplicates(&path);
        let review = review_binder(files, &path, duplicates)?;
        let read = |fs: &dyn FileSystem| -> Result<_> {
            let data = fs.try_read(&path)?.ok_or_else(|| save.missing(Role::Game))?;
            let is_encrypted = !sb_containers::is_dcx(&data) && !Bnd4::is(&data);
            let (binder, compression) = AnyBinder::read(&data, Kind::Regulation, save.game, &save.options)?;
            Ok((binder, compression, is_encrypted.then_some(data)))
        };
        let (mut binder, mut compression, mut encrypted) = read(fs)?;
        let mut is_changed = encrypted.is_some();
        let has_params = binder.files().iter().any(|entry| param_name(entry).is_some());
        let replace_all = save.from_vanilla || !is_loose && is_repacked && !has_params;
        if replace_all {
            let own;
            (binder, compression, own) = read(files.files().vanilla())?;
            encrypted = encrypted.or(own);
            is_changed = true;
        }

        let mut members = if replace_all { save.vanilla.at(&path) } else { save.members.at(&path) };
        let in_binder: HashSet<String> = binder.files().iter().filter_map(param_name).collect();
        // A loose-only param can have an unreadable namesake in the regulation.
        let is_in = |doc: &Doc| {
            let name = to_lower_invariant(&doc.name);
            in_binder.contains(&name) && members.params.loaded.contains_key(&name)
        };
        // Converting to loose would remove the newer member and publish a stale loose copy over it.
        let mut changed = HashSet::new();
        if is_loose && !replace_all {
            for entry in binder.files() {
                if let Some(name) = param_name(entry) {
                    if members.params.loaded.get(&name) != Some(&revision(&entry.bytes)) {
                        changed.insert(name);
                    }
                }
            }
        }
        // Standalone params (e.g. generators) are loose even in regulation mode. Review
        // every destination before the first write and before testing its current bytes.
        let mut writes = Vec::new();
        for (doc, target) in docs.iter().zip(&loose) {
            let extracting = is_loose && doc.file == regulation && is_in(doc);
            let write = extracting || (save.always || doc.is_unsaved) && (is_loose || !is_in(doc));
            if !write {
                continue;
            }
            let check = files.files().review_save(target)?;
            let name = to_lower_invariant(&doc.name);
            if !doc.is_unsaved {
                if changed.contains(&name) {
                    continue;
                }
                // A forced save may normalize only the loose version we read or last wrote.
                let known = save.members.at(target);
                let previous = known.params.loaded.get(&name);
                if fs.exists(target) {
                    if !save.always || previous != Some(&revision(&fs.read(target)?)) {
                        continue;
                    }
                } else if previous.is_some() {
                    continue;
                }
            }
            writes.push((doc, target, check, extracting));
        }
        let mut taken = HashSet::new();
        for (doc, path, check, extracting) in writes {
            let data = save.loose_bytes(doc)?;
            files.write_reviewed(check, &[(path, &data)])?;
            save.members.loose(path, &doc.name, &data);
            // A loose-origin edit after reopening must not consume a distinct member
            // left behind by an earlier extraction.
            if extracting {
                taken.insert(to_lower_invariant(&doc.name));
            }
        }
        let mut replaced = None;
        if is_loose {
            let entries = binder.files_mut();
            let count = entries.len();
            // Only a successful loose write consumes its regulation copies. An unchanged
            // loose override may have disappeared since load or even during this save.
            let mut keep = vec![true; count];
            for (name, indices) in places(entries, ".param") {
                if !taken.contains(&name) {
                    continue;
                }
                let copies = members.params.copies(&name, entries, &indices, false)?;
                if !copies.is_empty() {
                    for index in copies {
                        keep[index] = false;
                    }
                    members.params.loaded.remove(&name);
                    members.params.groups.remove(&name);
                }
            }
            let mut keep = keep.into_iter();
            entries.retain(|_| keep.next().unwrap_or(true));
            if entries.len() != count {
                is_changed = true;
                replaced = Some(members);
            }
        } else {
            let docs: Vec<_> = docs.iter().filter(|doc| is_in(doc)).collect();
            is_changed |= save.always || docs.iter().any(|doc| doc.is_unsaved);
            if is_changed {
                let mode = if replace_all { WriteMode::Vanilla } else { WriteMode::Project };
                replaced = Some(save.replace(binder.files_mut(), &docs, &path, mode)?);
            }
        }
        if is_changed {
            // The game reads one that isn't encrypted
            if let Some(encrypted) = encrypted.filter(|_| files.options().prev) {
                let backup = files.files().review_save(&copy)?;
                if !files.files().project().exists(&copy) {
                    files.files().write_reviewed(
                        backup,
                        &[(&copy, &encrypted)],
                        &sb_project::vfs::WriteOptions::NO_COPIES,
                    )?;
                }
            }
            let data = save.binder_bytes(&binder, Kind::Regulation, compression)?;
            files.write_reviewed(review, &[(&path, &data)])?;
            if let Some(members) = replaced {
                save.members.saved(&path, members);
            }
        }
        Ok(())
    }))
}

/// When loose mode is enabled after loading Data0.bdt, a pre-existing loose binder
/// can cover just part of the bank. Seed only the absent names from the loaded source.
/// Once the loose file was read or saved, a missing edit target is a real removal.
fn ds3_loose_members(
    save: &Save,
    docs: &[&Doc],
    packed: &VfsPath,
    entries: &mut Vec<BinderFile>,
    loose: &VfsPath,
    old: &mut [BinderFile],
) -> Result<Members> {
    let known = save.members.knows(loose);
    let mut present = places(old, ".param");
    if known {
        for doc in docs {
            present.entry(to_lower_invariant(&doc.name)).or_default();
        }
    }
    // The packed layout supplies at most one slot per existing loose occurrence.
    // This preserves partial groups on first load as well as subsequent deletions.
    entries.retain(|entry| {
        let slots = param_name(entry).and_then(|name| present.get_mut(&name));
        slots.is_none_or(|indices| indices.pop().is_some())
    });
    if known {
        return save.replace(old, docs, loose, WriteMode::Project);
    }
    let (existing, missing): (Vec<_>, Vec<_>) =
        docs.iter().copied().partition(|doc| present.contains_key(&to_lower_invariant(&doc.name)));
    let mut members = save.replace(old, &existing, loose, WriteMode::Project)?;
    if !missing.is_empty() {
        let inherited = save.replace(entries, &missing, packed, WriteMode::Project)?.params;
        members.params.loaded.extend(inherited.loaded.into_iter().filter(|(name, _)| !present.contains_key(name)));
        members.params.groups.extend(inherited.groups.into_iter().filter(|(name, _)| !present.contains_key(name)));
    }
    Ok(members)
}

/// Dark Souls III: `Data0.bdt`, and in the loose mode the binder that replaces the params in it.
fn ds3_job(
    save: &Arc<Save>,
    bank_files: &[ParamFile],
    docs: Vec<Doc>,
    stays: Vec<Stay>,
    is_loose: bool,
) -> Result<PendingFile> {
    let save = save.clone();
    let packed = bank_files.iter().find(|file| file.role == Role::Game).ok_or_else(|| save.missing(Role::Game))?;
    let (packed, loose) = (packed.path.clone(), VfsPath::new(DS3_LOOSE)?);
    let mut ids = ids(&docs);
    ids.extend(stays.iter().map(|stay| stay.id));
    let file = if is_loose && docs.iter().any(|doc| doc.is_unsaved) { &loose } else { &packed };
    let name = file.relative().to_owned();
    Ok(PendingFile::new(name, ids, vec![packed.clone(), loose.clone()], move |files| {
        save.begin(files, &docs)?;
        let project = files.files();
        let are_params_written = save.is_regulation_due() || docs.iter().any(|doc| doc.is_unsaved);
        let are_stays_written = !stays.is_empty() && (save.always || stays.iter().any(|stay| stay.is_unsaved));
        let revisions = if save.from_vanilla { &save.vanilla } else { &save.members };
        let duplicates = revisions.has_duplicates(&packed);
        // The first loose save establishes the source for subsequent edits. Without
        // that record a later removal would be mistaken for another first extraction.
        let conditional_loose = duplicates || revisions.has_duplicates(&loose) || !save.members.knows(&loose);
        let packed_review =
            (!is_loose || are_stays_written).then(|| review_binder(files, &packed, duplicates)).transpose()?;
        let loose_review =
            (is_loose && are_params_written).then(|| review_binder(files, &loose, conditional_loose)).transpose()?;
        let fs = if save.from_vanilla { project.vanilla() } else { project.fs() };
        let data = fs.try_read(&packed)?.ok_or_else(|| save.missing(Role::Game))?;
        let (mut binder, compression) = AnyBinder::read(&data, Kind::Regulation, save.game, &save.options)?;

        let all: Vec<_> = docs.iter().collect();
        let mut loose_data = None;
        if let Some(review) = loose_review {
            let is_param = |entry: &&BinderFile| param_name(entry).is_some();
            let mut entries: Vec<_> = binder.files().iter().filter(is_param).cloned().collect();
            let mode = if save.from_vanilla { WriteMode::Vanilla } else { WriteMode::Project };
            // An editor retry after approval must reproduce the checked bytes, even in
            // another minute. Reuse the source version instead of a fresh timestamp.
            let mut header = Bnd4::default();
            // What couldn't be loaded, or is only in the loose one
            let mut members = if let Some(data) = project.fs().try_read(&loose)?.filter(|_| !save.from_vanilla) {
                let (mut old, _) = AnyBinder::read(&data, Kind::Bnd4, save.game, &save.options)?;
                if conditional_loose {
                    header.version = old.version_text().to_owned();
                }
                let members = ds3_loose_members(&save, &all, &packed, &mut entries, &loose, old.files_mut())?;
                // Overlay each occurrence once. A second copy can have different data.
                let mut available = places(&entries, ".param");
                for indices in available.values_mut() {
                    indices.reverse();
                }
                for old in old.files() {
                    let Some(name) = param_name(old) else { continue };
                    match available.get_mut(&name).and_then(Vec::pop) {
                        Some(index) => entries[index].bytes.clone_from(&old.bytes),
                        None => entries.push(old.clone()),
                    }
                }
                members
            } else {
                if !save.from_vanilla && !project.writes_redirected() && save.members.knows(&loose) {
                    return Err(save.missing(Role::LooseGame));
                }
                if conditional_loose {
                    header.version = binder.version_text().to_owned();
                }
                save.replace(&mut entries, &all, &packed, mode)?
            };
            members.params.loose_layout(&entries);
            members.stays = Selections::default();
            let format = Format::COMPRESSION | Format::FLAG6 | Format::LONG_OFFSETS | Format::NAMES1;
            let new = AnyBinder::Bnd4(Bnd4 { files: entries, format, ..header });
            loose_data = Some((review, save.binder_bytes(&new, Kind::Bnd4, DcxType::DcxDflt10000_44_9)?, members));
        }
        if let Some(review) = packed_review {
            let mode = if save.from_vanilla {
                WriteMode::Vanilla
            } else if is_loose {
                WriteMode::Mirror
            } else {
                WriteMode::Project
            };
            let mut members = save.replace(binder.files_mut(), &all, &packed, mode)?;
            // Stay params are already raw bytes. Clean ones need no transformations on a normal save.
            let places = places(binder.files(), ".stayparam");
            for stay in stays.iter().filter(|stay| stay.is_unsaved || save.from_vanilla) {
                let key = to_lower_invariant(&stay.name);
                match places.get(&key) {
                    Some(indices) => {
                        let copies = members.stays.copies(&stay.name, binder.files(), indices, true)?;
                        for index in copies {
                            binder.files_mut()[index].bytes.clone_from(&stay.data);
                        }
                        members.stays.loaded.insert(key, revision(&stay.data));
                    }
                    None if !stay.is_unsaved => {}
                    None => return Err(AppError::not_found((save.text)("PARAM_Save_Param_Gone", &[&stay.name]))),
                }
            }
            let data = save.binder_bytes(&binder, Kind::Regulation, compression)?;
            files.write_reviewed(review, &[(&packed, &data)])?;
            save.members.saved(&packed, members);
        }
        if let Some((review, data, members)) = loose_data {
            files.write_reviewed(review, &[(&loose, &data)])?;
            save.members.saved(&loose, members);
        }
        Ok(())
    }))
}

#[test]
fn recovery_tracks_the_copy_without_changing_the_open_banks_binder_revisions() {
    let path = VfsPath::new("regulation.bin").unwrap();
    let bank = BinderRevisions::default();
    let mut old = Members::default();
    old.params.loaded.insert("param".to_owned(), revision(b"original"));
    let mut new = Members::default();
    new.params.loaded.insert("param".to_owned(), revision(b"recovered"));
    bank.for_save(false).saved(&path, old.clone());
    let recovery = bank.for_save(true);
    assert_eq!(recovery.at(&path), old);
    recovery.saved(&path, new.clone());
    assert_eq!(recovery.at(&path), new);
    assert_eq!(bank.at(&path), old);
}
