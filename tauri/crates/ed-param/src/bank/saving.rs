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
use sb_project::vfs::{FileSystem, Text, VfsPath};
use sb_settings::{Localization, Settings};
use sha2::{Digest, Sha256};

use super::files::{has_extension, stem, AnyBinder, Kind, MapParam, ParamFile, Role, DES_GAME, DS3_LOOSE};
use super::{names, text_of, Against, ParamBanks, ParamDoc};
use crate::ac_assembly;
use crate::assets::source::in_parallel;

type Members = HashMap<String, [u8; 32]>;

/// Independent of undo. A save holds the save turn and shares this record with the loaded bank.
/// The packed and loose DS3 binders can have different bytes for the same param.
/// Each loose DS2 file has its own single-member record, including after reopening the project.
#[derive(Debug, Clone, Default)]
pub(super) struct BinderRevisions(Arc<Mutex<HashMap<VfsPath, Members>>>);

impl BinderRevisions {
    pub(super) fn paths(&self) -> HashSet<VfsPath> {
        self.0.lock().keys().cloned().collect()
    }

    pub(super) fn read(&self, path: &VfsPath, entries: &[BinderFile], ignore_asserts: bool) {
        let members = places(entries).into_iter().map(|(name, indices)| {
            let loaded = first_readable(entries, &indices, ignore_asserts);
            (name, revision(&entries[loaded].bytes))
        });
        self.saved(path, members.collect());
    }

    fn at(&self, path: &VfsPath) -> Members {
        self.0.lock().get(path).cloned().unwrap_or_default()
    }

    pub(super) fn loose(&self, path: &VfsPath, name: &str, data: &[u8]) {
        self.saved(path, Members::from([(to_lower_invariant(name), revision(data))]));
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
    is_stripped: bool,
    /// Nothing is written without names while they are nowhere else.
    are_names_safe: AtomicBool,
    warnings: Mutex<Vec<String>>,
    text: Text,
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
    /// An upgrade or repack starts from vanilla (`base` is None) and deliberately replaces every matching member.
    fn replace(&self, entries: &mut [BinderFile], docs: &[&Doc], base: Option<&VfsPath>) -> Result<Members> {
        let mut members = base.map(|path| self.members.at(path)).unwrap_or_default();
        let places = places(entries);
        let mut found = Vec::with_capacity(docs.len());
        for doc in docs {
            let name = to_lower_invariant(&doc.name);
            match places.get(&name) {
                Some(indices) => {
                    let loaded = first_readable(entries, indices, self.options.ignore_asserts);
                    let original = &entries[loaded].bytes;
                    // Even clean params may need row-size fixes or stripped names. Only do that to our own revision.
                    // Never adopt a skipped sibling as the new baseline for the next save.
                    if base.is_some() && !doc.is_unsaved && members.get(&name) != Some(&revision(original)) {
                        continue;
                    }
                    let copies: Vec<_> =
                        indices.iter().copied().filter(|index| entries[*index].bytes == *original).collect();
                    found.push((copies, *doc));
                }
                None if base.is_none() || !doc.is_unsaved => {}
                None => return Err(AppError::not_found((self.text)("PARAM_Save_Param_Gone", &[&doc.name]))),
            }
        }
        for ((indices, doc), bytes) in found.iter().zip(in_parallel(&found, |(_, doc)| self.param_bytes(doc))) {
            let bytes = bytes?;
            if entries[indices[0]].bytes == bytes && base.is_some() && !doc.is_unsaved {
                continue;
            }
            members.insert(to_lower_invariant(&doc.name), revision(&bytes));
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

fn places(entries: &[BinderFile]) -> HashMap<String, Vec<usize>> {
    let mut places: HashMap<String, Vec<usize>> = HashMap::with_capacity(entries.len());
    for (index, entry) in entries.iter().enumerate() {
        if let Some(name) = param_name(entry) {
            places.entry(name).or_default().push(index);
        }
    }
    places
}

fn first_readable(entries: &[BinderFile], indices: &[usize], ignore_asserts: bool) -> usize {
    if indices.len() < 2 {
        return indices[0];
    }
    let is_readable = |index: &usize| Param::from_bytes_with(&entries[*index].bytes, ignore_asserts).is_ok();
    indices.iter().copied().find(is_readable).unwrap_or(indices[0])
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
        let review = project.review_save(target)?;
        let base = if fs.exists(target) { target } else { &file.path };
        let data = fs.try_read(base)?.ok_or_else(|| save.missing(file.role))?;
        let (mut binder, compression) = AnyBinder::read(&data, file.kind, save.game, &save.options)?;
        let members =
            save.replace(binder.files_mut(), &docs.iter().collect::<Vec<_>>(), (!is_upgrade).then_some(base))?;
        let data = save.binder_bytes(&binder, file.kind, compression)?;
        files.write_reviewed(review, &[(target, &data)])?;
        save.members.saved(target, members);
        Ok(())
    }))
}

/// Demon's Souls: all variants of the file, since nobody knows which one the game will use.
fn save_des(save: &Save, files: &SaveFiles, paths: &[VfsPath], docs: &[Doc]) -> Result<()> {
    let fs = files.files().fs();
    let reviews = paths.iter().map(|path| files.files().review_save(path)).collect::<Result<Vec<_>>>()?;
    let base = paths.iter().find(|path| fs.exists(path)).ok_or_else(|| save.missing(Role::Game))?;
    let (mut binder, _) = AnyBinder::read(&fs.read(base)?, Kind::Bnd3, save.game, &save.options)?;
    let members = save.replace(binder.files_mut(), &docs.iter().collect::<Vec<_>>(), Some(base))?;
    let packed = save.binder_bytes(&binder, Kind::Bnd3, DcxType::DcxEdge)?;
    let plain = save.binder_bytes(&binder, Kind::Bnd3, DcxType::None)?;
    for ((pair, checks), is_always) in paths.chunks(2).zip(reviews.chunks(2)).zip([false, true]) {
        let ([packed_path, plain_path], [packed_check, plain_check]) = (pair, checks) else { continue };
        let has_plain = fs.exists(plain_path);
        let is_packed_written = is_always || fs.exists(packed_path);
        if is_packed_written {
            files.write_reviewed(packed_check.clone(), &[(packed_path, &packed)])?;
        }
        // One that is there was written with the other. Writing it again would make its backup the new file
        let is_done = has_plain && is_packed_written && sb_containers::is_dcx(&packed);
        if (is_always || has_plain) && !is_done {
            files.write_reviewed(plain_check.clone(), &[(plain_path, &plain)])?;
        }
    }
    save.members.saved(base, members);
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
        let review = files.files().review_save(&path)?;
        // Guard both new extractions and loose params read directly on a subsequent load.
        let mut loose_reviews = HashMap::new();
        if is_loose {
            for (doc, target) in docs.iter().zip(&loose) {
                if doc.file == regulation || save.always || doc.is_unsaved {
                    loose_reviews.insert(doc.id, files.files().review_save(target)?);
                }
            }
        }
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

        let in_binder: HashSet<String> = binder.files().iter().filter_map(param_name).collect();
        let is_in = |doc: &Doc| in_binder.contains(&to_lower_invariant(&doc.name));
        // Converting to loose would remove the newer member and publish a stale loose copy over it.
        let mut changed = HashSet::new();
        if is_loose && !replace_all {
            let members = save.members.at(&path);
            for entry in binder.files() {
                if let Some(name) = param_name(entry) {
                    if members.get(&name) != Some(&revision(&entry.bytes)) {
                        changed.insert(name);
                    }
                }
            }
            // A forced save may normalize the loose version this bank read or wrote.
            // Reopening an extracted param makes its loose file the document's origin.
            if save.always {
                for (doc, target) in docs.iter().zip(&loose) {
                    if doc.is_unsaved || !fs.exists(target) {
                        continue;
                    }
                    let name = to_lower_invariant(&doc.name);
                    let ours = match save.members.at(target).get(&name) {
                        Some(written) => *written == revision(&fs.read(target)?),
                        None => false,
                    };
                    if !ours {
                        changed.insert(name);
                    }
                }
            }
        }
        // Leave an unreadable loose file and its regulation entry alone until the user edits this param.
        let is_kept = |(doc, path): (&Doc, &VfsPath)| {
            is_loose
                && !doc.is_unsaved
                && (changed.contains(&to_lower_invariant(&doc.name))
                    || !save.always && doc.file == regulation && is_in(doc) && fs.exists(path))
        };
        let kept: Vec<bool> = docs.iter().zip(&loose).map(is_kept).collect();
        for ((doc, path), is_kept) in docs.iter().zip(&loose).zip(&kept) {
            let is_written = match is_loose {
                _ if *is_kept => false,
                // Those that are taken out of the regulation below must not be lost. C# doesn't write them
                true => save.always || doc.is_unsaved || doc.file == regulation && is_in(doc),
                false => (save.always || doc.is_unsaved) && !is_in(doc),
            };
            if is_written {
                if let Some(check) = loose_reviews.remove(&doc.id) {
                    let data = save.loose_bytes(doc)?;
                    files.write_reviewed(check, &[(path, &data)])?;
                    save.members.loose(path, &doc.name, &data);
                } else {
                    save.write_param(files, path, doc)?;
                }
            }
        }
        let mut members = None;
        if is_loose {
            // Those that couldn't be loaded stay. C# loses them
            let taken = docs.iter().zip(&kept).filter(|(_, is_kept)| !**is_kept);
            let taken: HashSet<_> = taken.map(|(doc, _)| to_lower_invariant(&doc.name)).collect();
            let entries = binder.files_mut();
            let count = entries.len();
            entries.retain(|entry| param_name(entry).is_none_or(|name| !taken.contains(&name)));
            is_changed |= entries.len() != count;
        } else {
            let docs: Vec<_> = docs.iter().filter(|doc| is_in(doc)).collect();
            is_changed |= save.always || docs.iter().any(|doc| doc.is_unsaved);
            if is_changed {
                members = Some(save.replace(binder.files_mut(), &docs, (!replace_all).then_some(&path))?);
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
            if let Some(members) = members {
                save.members.saved(&path, members);
            }
        }
        Ok(())
    }))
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
        let packed_review = (!is_loose || are_stays_written).then(|| project.review_save(&packed)).transpose()?;
        let loose_review = (is_loose && are_params_written).then(|| project.review_save(&loose)).transpose()?;
        let fs = if save.from_vanilla { project.vanilla() } else { project.fs() };
        let data = fs.try_read(&packed)?.ok_or_else(|| save.missing(Role::Game))?;
        let (mut binder, compression) = AnyBinder::read(&data, Kind::Regulation, save.game, &save.options)?;

        let all: Vec<_> = docs.iter().collect();
        let mut loose_data = None;
        if let Some(review) = loose_review {
            let is_param = |entry: &&BinderFile| param_name(entry).is_some();
            let mut entries: Vec<_> = binder.files().iter().filter(is_param).cloned().collect();
            let mut base = (!save.from_vanilla).then_some(&packed);
            // What couldn't be loaded, or is only in the loose one
            if let Some(data) = project.fs().try_read(&loose)?.filter(|_| !save.from_vanilla) {
                base = Some(&loose);
                let (old, _) = AnyBinder::read(&data, Kind::Bnd4, save.game, &save.options)?;
                // Overlay each occurrence once. A second copy can have different data.
                let mut available = places(&entries);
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
            }
            let members = save.replace(&mut entries, &all, base)?;
            let format = Format::COMPRESSION | Format::FLAG6 | Format::LONG_OFFSETS | Format::NAMES1;
            let new = AnyBinder::Bnd4(Bnd4 { files: entries, format, ..Bnd4::default() });
            loose_data = Some((review, save.binder_bytes(&new, Kind::Bnd4, DcxType::DcxDflt10000_44_9)?, members));
        }
        if let Some(review) = packed_review {
            // In the loose mode it may lack params that only the loose file has
            let has = |doc: &Doc| {
                let name = to_lower_invariant(&doc.name);
                binder.files().iter().any(|entry| param_name(entry).as_ref() == Some(&name))
            };
            let docs: Vec<_> = all.into_iter().filter(|doc| !is_loose || has(doc)).collect();
            let members = save.replace(binder.files_mut(), &docs, (!save.from_vanilla).then_some(&packed))?;
            // Stay params are already raw bytes. Clean ones need no transformations on a normal save.
            for stay in stays.iter().filter(|stay| stay.is_unsaved || save.from_vanilla) {
                let is_it = |entry: &&mut BinderFile| {
                    entry.name.as_deref().is_some_and(|name| {
                        has_extension(name, ".stayparam") && stem(name).eq_ignore_ascii_case(&stay.name)
                    })
                };
                match binder.files_mut().iter_mut().find(is_it) {
                    Some(entry) => entry.bytes.clone_from(&stay.data),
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
    let old = Members::from([("param".to_owned(), revision(b"original"))]);
    let new = Members::from([("param".to_owned(), revision(b"recovered"))]);
    bank.for_save(false).saved(&path, old.clone());
    let recovery = bank.for_save(true);
    assert_eq!(recovery.at(&path), old);
    recovery.saved(&path, new.clone());
    assert_eq!(recovery.at(&path), new);
    assert_eq!(bank.at(&path), old);
}
