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

use super::files::{has_extension, stem, AnyBinder, Kind, MapParam, ParamFile, Role, DES_GAME, DS3_LOOSE};
use super::{names, text_of, Against, ParamBanks, ParamDoc};
use crate::ac_assembly;
use crate::assets::source::in_parallel;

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
    let always = settings.param_editor.ParamEditor_Allow_Unmodified_Save && !model.files.writes_redirected();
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
    fn replace(&self, entries: &mut [BinderFile], docs: &[&Doc]) -> Result<()> {
        let mut places: HashMap<String, Vec<usize>> = HashMap::with_capacity(entries.len());
        for (index, entry) in entries.iter().enumerate() {
            if let Some(name) = param_name(entry) {
                places.entry(name).or_default().push(index);
            }
        }
        let mut found = Vec::with_capacity(docs.len());
        for doc in docs {
            match places.get(&to_lower_invariant(&doc.name)) {
                Some(indices) => found.push((self.copies(entries, indices), *doc)),
                None if self.from_vanilla || !doc.is_unsaved => {}
                None => return Err(AppError::not_found((self.text)("PARAM_Save_Param_Gone", &[&doc.name]))),
            }
        }
        for ((indices, _), bytes) in found.iter().zip(in_parallel(&found, |(_, doc)| self.param_bytes(doc))) {
            let bytes = bytes?;
            for index in indices {
                entries[*index].bytes.clone_from(&bytes);
            }
        }
        Ok(())
    }

    /// Of entries with the same name, the one that was loaded and those with the same content.
    fn copies(&self, entries: &[BinderFile], indices: &[usize]) -> Vec<usize> {
        if indices.len() < 2 {
            return indices.to_vec();
        }
        let is_readable =
            |index: &&usize| Param::from_bytes_with(&entries[**index].bytes, self.options.ignore_asserts).is_ok();
        let loaded = indices.iter().find(is_readable).unwrap_or(&indices[0]);
        let bytes = &entries[*loaded].bytes;
        indices.iter().copied().filter(|index| entries[*index].bytes == *bytes).collect()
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
        let plain = self.param_bytes(doc)?;
        let compression = self.compression_for(Kind::Loose, doc.compression);
        files.write(path, &compress_for_save(plain, compression, &self.text)?)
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
        let base = if fs.exists(target) { target } else { &file.path };
        let data = fs.try_read(base)?.ok_or_else(|| save.missing(file.role))?;
        let (mut binder, compression) = AnyBinder::read(&data, file.kind, save.game, &save.options)?;
        save.replace(binder.files_mut(), &docs.iter().collect::<Vec<_>>())?;
        files.write(target, &save.binder_bytes(&binder, file.kind, compression)?)
    }))
}

/// Demon's Souls: all variants of the file, since nobody knows which one the game will use.
fn save_des(save: &Save, files: &SaveFiles, paths: &[VfsPath], docs: &[Doc]) -> Result<()> {
    let fs = files.files().fs();
    let base = paths.iter().find(|path| fs.exists(path)).ok_or_else(|| save.missing(Role::Game))?;
    let (mut binder, _) = AnyBinder::read(&fs.read(base)?, Kind::Bnd3, save.game, &save.options)?;
    save.replace(binder.files_mut(), &docs.iter().collect::<Vec<_>>())?;
    let packed = save.binder_bytes(&binder, Kind::Bnd3, DcxType::DcxEdge)?;
    let plain = save.binder_bytes(&binder, Kind::Bnd3, DcxType::None)?;
    for (pair, is_always) in paths.chunks(2).zip([false, true]) {
        let [packed_path, plain_path] = pair else { continue };
        let has_plain = fs.exists(plain_path);
        let is_packed_written = is_always || fs.exists(packed_path);
        if is_packed_written {
            files.write(packed_path, &packed)?;
        }
        // One that is there was written with the other. Writing it again would make its backup the new file
        let is_done = has_plain && is_packed_written && sb_containers::is_dcx(&packed);
        if (is_always || has_plain) && !is_done {
            files.write(plain_path, &plain)?;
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
        let read = |fs: &dyn FileSystem| -> Result<_> {
            let data = fs.try_read(&path)?.ok_or_else(|| save.missing(Role::Game))?;
            let is_encrypted = !sb_containers::is_dcx(&data) && !Bnd4::is(&data);
            let (binder, compression) = AnyBinder::read(&data, Kind::Regulation, save.game, &save.options)?;
            Ok((binder, compression, is_encrypted.then_some(data)))
        };
        let (mut binder, mut compression, mut encrypted) = read(fs)?;
        let mut is_changed = encrypted.is_some();
        let has_params = binder.files().iter().any(|entry| param_name(entry).is_some());
        if save.from_vanilla || !is_loose && is_repacked && !has_params {
            let own;
            (binder, compression, own) = read(files.files().vanilla())?;
            encrypted = encrypted.or(own);
            is_changed = true;
        }

        let in_binder: HashSet<String> = binder.files().iter().filter_map(param_name).collect();
        let is_in = |doc: &Doc| in_binder.contains(&to_lower_invariant(&doc.name));
        // A file of its own that couldn't be read. Neither it nor the param of the regulation is touched until that is edited
        let is_kept = |(doc, path): (&Doc, &VfsPath)| {
            is_loose && !save.always && !doc.is_unsaved && doc.file == regulation && is_in(doc) && fs.exists(path)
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
                save.write_param(files, path, doc)?;
            }
        }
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
                save.replace(binder.files_mut(), &docs)?;
            }
        }
        if is_changed {
            // The game reads one that isn't encrypted
            if let Some(encrypted) = encrypted.filter(|_| files.options().prev) {
                if !files.files().project().exists(&copy) {
                    files.files().write(&copy, &encrypted, &sb_project::vfs::WriteOptions::NO_COPIES)?;
                }
            }
            files.write(&path, &save.binder_bytes(&binder, Kind::Regulation, compression)?)?;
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
        let fs = if save.from_vanilla { project.vanilla() } else { project.fs() };
        let data = fs.try_read(&packed)?.ok_or_else(|| save.missing(Role::Game))?;
        let (mut binder, compression) = AnyBinder::read(&data, Kind::Regulation, save.game, &save.options)?;

        let all: Vec<_> = docs.iter().collect();
        let are_params_written = save.is_regulation_due() || docs.iter().any(|doc| doc.is_unsaved);
        let are_stays_written = !stays.is_empty() && (save.always || stays.iter().any(|stay| stay.is_unsaved));
        let mut loose_data = None;
        if is_loose && are_params_written {
            let is_param = |entry: &&BinderFile| param_name(entry).is_some();
            let mut entries: Vec<_> = binder.files().iter().filter(is_param).cloned().collect();
            // What couldn't be loaded, or is only in the loose one
            if let Some(data) = project.fs().try_read(&loose)?.filter(|_| !save.from_vanilla) {
                let (old, _) = AnyBinder::read(&data, Kind::Bnd4, save.game, &save.options)?;
                for old in old.files().iter().filter(is_param) {
                    match entries.iter_mut().find(|entry| param_name(entry) == param_name(old)) {
                        Some(entry) => entry.bytes.clone_from(&old.bytes),
                        None => entries.push(old.clone()),
                    }
                }
            }
            save.replace(&mut entries, &all)?;
            let format = Format::COMPRESSION | Format::FLAG6 | Format::LONG_OFFSETS | Format::NAMES1;
            let new = AnyBinder::Bnd4(Bnd4 { files: entries, format, ..Bnd4::default() });
            loose_data = Some(save.binder_bytes(&new, Kind::Bnd4, DcxType::DcxDflt10000_44_9)?);
        }
        if !is_loose || are_stays_written {
            // In the loose mode it may lack params that only the loose file has
            let has = |doc: &Doc| {
                let name = to_lower_invariant(&doc.name);
                binder.files().iter().any(|entry| param_name(entry).as_ref() == Some(&name))
            };
            let docs: Vec<_> = all.into_iter().filter(|doc| !is_loose || has(doc)).collect();
            save.replace(binder.files_mut(), &docs)?;
            for stay in &stays {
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
            files.write(&packed, &save.binder_bytes(&binder, Kind::Regulation, compression)?)?;
        }
        if let Some(data) = loose_data {
            files.write(&loose, &data)?;
        }
        Ok(())
    }))
}
