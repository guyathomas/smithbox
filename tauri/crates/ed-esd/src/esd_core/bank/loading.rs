//! Finding the containers and reading them, and the editor as the host knows it.

use std::collections::HashMap;
use std::sync::Arc;

use indexmap::map::Entry;
use indexmap::IndexMap;
use sb_containers::{dcx, read_file_with, BinderFile, Bnd3, Bnd4, DcxType, ReadOptions};
use sb_contract::event::{Cause, DocChanged};
use sb_contract::{
    AppError, Availability, ChangedIds, Descriptor, DocId, Editor, Event, Project, ProjectType, Result, SaveReport,
    SaveScope, TaskContext, UnsavedFile,
};
use sb_edit::{wait_for_saves, DocKey, Edit, UnsavedRule};
use sb_fx::esd::binder::{entry_name, is_esd};
use sb_fx::esd::{to_esd, DlseSource};
use sb_fx::esddlse::EsdDlse;
use sb_io::SoulsFile;
use sb_project::project_model::{self, containers_game, read_options, FileEntry, ProjectModel};
use sb_project::vfs::{Text, VfsPath};
use sb_scripts::{Edd, Esd};
use sb_settings::{Assets, Localization, Settings};

use super::containers::{kind_of, no_container, unsaved, Contents, DiskImage, Scripts};
use super::links::Opener;
use super::{comments, explained, text, text_of, Container, EsdBank, EsdFile, Origin, EDITOR};
use crate::esd_core::catalog::Catalog;
use crate::esd_core::{count_objects, EsdModel};
use crate::ui::EsdViews;

const EXTENSIONS: [&str; 4] = ["esd", "talkesdbnd", "chresdbnd", "menuesdbnd"];

/// What files are read with.
pub(super) struct Reading {
    pub model: ProjectModel,
    options: ReadOptions,
    pub text: Text,
}

impl Reading {
    pub fn new(project: &Project) -> Result<Self> {
        let model = project.parts.get::<ProjectModel>()?.clone();
        let game = containers_game(model.descriptor.project_type)?;
        let options = read_options(game, &project.shared.get::<Settings>());
        Ok(Self { model, options, text: text_of(project.shared.get::<Localization>()) })
    }

    fn is_des(&self) -> bool {
        self.model.descriptor.project_type == ProjectType::DES
    }
}

/// Lists the ESD files of the project and its game, and reads the catalogue. A second call replaces everything, also what
/// is unsaved.
pub fn load(cx: &TaskContext) -> Result<()> {
    wait_for_saves(cx)?;
    let reading = cx.read(Reading::new)?;
    let catalog = Catalog::load(reading.model.descriptor.project_type, &Assets::path("ESD")).unwrap_or_else(|error| {
        tracing::error!("{}", (reading.text)("ESD_Data_Failed_Load_Catalogue", &[&error.to_string()]));
        None
    });
    let containers = find_containers(cx, &reading)?;
    cx.edit(|project| {
        if project.is_saving() {
            return Err(AppError::conflict(text(project, "ESD_Core_Being_Saved", &[])));
        }
        unload(project)?;
        let mut bank =
            EsdBank { catalog, is_des: reading.is_des(), opener: Opener::new(cx.host()), ..EsdBank::default() };
        for mut container in containers {
            container.doc = project.open_doc(DocKey::new(EDITOR, container.path.as_str()), UnsavedRule::Differs)?;
            bank.listed.push(container.doc);
            bank.containers.insert(container.doc, container);
        }
        tracing::info!("{}", text(project, "ESD_Data_Setup_Primary_Bank_PASS", &[&bank.listed.len()]));
        project.parts.insert(bank);
        project.parts.insert(EsdViews::default());
        crate::tools::prepare(project);
        // A link of another editor may wait for a file of the list that was there before
        announce_read(project, Vec::new());
        Ok(())
    })
}

fn announce_read(project: &Project, docs: Vec<DocId>) {
    project.emit(Event::DocChanged(DocChanged {
        project: project.id,
        cause: Cause::Replace,
        version: project.next_version(),
        docs,
        ids: ChangedIds::All,
    }));
}

/// Closes the ESD files with all that is unsaved in them. Undo steps that touched them are dropped.
pub fn unload(project: &mut Project) -> Result<()> {
    let open: Vec<_> = project.documents().of(EDITOR).map(|(doc, _)| doc).collect();
    for doc in open {
        project.close_doc(doc)?;
    }
    project.parts.remove::<EsdBank>();
    project.parts.remove::<EsdViews>();
    crate::tools::forget_all(project);
    crate::merge::unload(project);
    Ok(())
}

/// In the order of the list, without ids.
fn find_containers(cx: &TaskContext, reading: &Reading) -> Result<Vec<Container>> {
    let files = &reading.model.files;
    let mut edds = HashMap::new();
    let mut entries: IndexMap<String, &FileEntry> = IndexMap::new();
    for entry in reading.model.locator.files() {
        if &*entry.extension == "edd" {
            edds.entry(sb_io::encoding::to_lower_invariant(&entry.name)).or_insert(&entry.path);
        }
        if EXTENSIONS.contains(&&*entry.extension) {
            // Of a file that is there both ways the compressed one counts
            let key = entry.path.key();
            match entries.entry(key.strip_suffix(".dcx").unwrap_or(key).to_owned()) {
                Entry::Vacant(place) => drop(place.insert(entry)),
                Entry::Occupied(mut place) if entry.path.has_extension(".dcx") => drop(place.insert(entry)),
                Entry::Occupied(_) => {}
            }
        }
    }
    let mut containers = Vec::new();
    for entry in entries.into_values() {
        cx.check()?;
        let is_binder = &*entry.extension != "esd";
        if !is_binder && reading.is_des() && !is_loose_dlse(reading, &entry.path) {
            continue;
        }
        containers.push(Container {
            doc: DocId(0),
            path: entry.path.clone(),
            name: if is_binder { format!("{}.{}", entry.name, entry.extension) } else { entry.name.clone() },
            kind: kind_of(&entry.path),
            is_binder,
            origin: if files.project().exists(&entry.path) { Origin::Project } else { Origin::Game },
            in_game: files.vanilla().exists(&entry.path),
            is_reverting: false,
            contents: Contents::NotRead,
            disk: None,
            edd: edds.get(&sb_io::encoding::to_lower_invariant(&entry.name)).map(|path| (*path).clone()),
            comments: Default::default(),
        });
    }
    containers.sort_by(Container::order);
    Ok(containers)
}

/// Whether Demon's Souls loads this ESD. It also has old ones that no longer work, and one in XML.
fn is_loose_dlse(reading: &Reading, path: &VfsPath) -> bool {
    let data = reading.model.files.fs().try_read(path).ok().flatten();
    let raw = data.as_deref().and_then(|data| dcx::unwrap_dcx(data, &reading.options).ok());
    raw.is_some_and(|(raw, _)| raw.starts_with(b"DLSE\0\x02\0\x03"))
}

/// The content of an ESD before it gets its ids.
enum Parsed {
    Esd(Esd, DcxType),
    Dlse(Esd, Box<DlseSource>, DcxType),
}

struct ReadFile {
    name: String,
    entry_name: Option<String>,
    content: Result<Parsed>,
    unreadable: Option<Arc<[u8]>>,
    names: EddNames,
}

impl ReadFile {
    fn into_file(self, project: &Project, container: DocId, is_des: bool) -> EsdFile {
        EsdFile {
            id: project.new_id(),
            container,
            name: self.name,
            entry_name: self.entry_name,
            is_dlse: is_des || matches!(self.content, Ok(Parsed::Dlse(..))),
            content: self.content.map(|parsed| Arc::new(parsed.into_model(project))),
            unreadable: self.unreadable,
            revision: 0,
            saved: Some(0),
            names: self.names,
            comments: Default::default(),
        }
    }
}

/// The names that Dark Souls II ships for the machines of an ESD, and by machine for the states.
#[derive(Debug, Default)]
pub(super) struct EddNames {
    pub machines: HashMap<i64, String>,
    pub states: HashMap<(i64, i64), String>,
}

impl Parsed {
    fn read(data: &[u8], options: &ReadOptions) -> Result<Self> {
        let (raw, compression) = dcx::unwrap_dcx(data, options)?;
        if raw.starts_with(b"DLSE") {
            let (dlse, _) = read_file_with::<EsdDlse>(&raw, options)?;
            let (esd, source) = to_esd(&dlse)?;
            return Ok(Self::Dlse(esd, Box::new(source), compression));
        }
        Ok(Self::Esd(read_file_with::<Esd>(&raw, options)?.0, compression))
    }

    fn into_model(self, project: &Project) -> EsdModel {
        let (Self::Esd(esd, _) | Self::Dlse(esd, ..)) = &self;
        let mut ids = project.ids(count_objects(esd));
        let mut new_id = || ids.next().unwrap_or_else(|| project.new_id());
        match self {
            Self::Esd(esd, compression) => EsdModel::from_esd(&esd, compression, &mut new_id),
            Self::Dlse(esd, source, compression) => EsdModel::from_dlse(&esd, *source, compression, &mut new_id),
        }
    }
}

impl EddNames {
    /// They are only for the user, so a file that can't be read is none.
    fn read(reading: &Reading, path: &VfsPath) -> Self {
        let mut names = Self::default();
        let data = reading.model.files.fs().try_read(path);
        let edd =
            data.and_then(|data| Ok(data.map(|data| read_file_with::<Edd>(&data, &reading.options)).transpose()?));
        let edd = edd.unwrap_or_else(|error| {
            tracing::error!("{}: {error}", (reading.text)("ESD_Data_Log_Failed_to_Read_Edd", &[path.as_str()]));
            None
        });
        for machine in edd.into_iter().flat_map(|(edd, _)| edd.machines) {
            let id = machine.id.into();
            if !machine.name.is_empty() {
                names.machines.entry(id).or_insert(machine.name);
            }
            for state in machine.states.into_iter().filter(|state| !state.name.is_empty()) {
                names.states.entry((id, state.id)).or_insert(state.name);
            }
        }
        names
    }
}

/// The entries of a BND3 or BND4, whichever it is.
pub(crate) enum AnyBinder {
    Bnd3(Bnd3),
    Bnd4(Bnd4),
}

impl AnyBinder {
    pub fn read(data: &[u8], options: &ReadOptions) -> Result<(Self, DcxType)> {
        let (raw, compression) = dcx::unwrap_dcx(data, options)?;
        let binder = match raw.starts_with(b"BND4") {
            true => Self::Bnd4(read_file_with(&raw, options)?.0),
            false => Self::Bnd3(read_file_with(&raw, options)?.0),
        };
        Ok((binder, compression))
    }

    pub fn files_mut(&mut self) -> &mut Vec<BinderFile> {
        match self {
            Self::Bnd3(binder) => &mut binder.files,
            Self::Bnd4(binder) => &mut binder.files,
        }
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        Ok(match self {
            Self::Bnd3(binder) => binder.to_bytes(),
            Self::Bnd4(binder) => binder.to_bytes(),
        }?)
    }
}

/// What of a container is needed to read it without a lock.
struct Wanted {
    path: VfsPath,
    name: String,
    is_binder: bool,
    edd: Option<VfsPath>,
    /// Of its document. Another one means that the file may be another too.
    version: Option<u32>,
}

impl Wanted {
    fn new(container: &Container, version: Option<u32>) -> Self {
        let Container { path, name, is_binder, edd, .. } = container;
        Self { path: path.clone(), name: name.clone(), is_binder: *is_binder, edd: edd.clone(), version }
    }

    fn read(&self, reading: &Reading) -> Result<(Vec<ReadFile>, DiskImage)> {
        let text = &reading.text;
        let failed = |error| explained(text("ESD_Data_Log_Failed_to_Read_File", &[self.path.as_str()]), error);
        let missing = || AppError::not_found(text("ESD_Data_Log_Failed_to_Find_File", &[self.path.as_str()]));
        let data = reading.model.files.fs().try_read(&self.path).map_err(failed)?.ok_or_else(missing)?;
        let content = |name: &str, data: &[u8]| {
            let message = || text("ESD_Data_Log_Failed_to_Read_Entry", &[name, self.path.as_str()]);
            Parsed::read(data, &reading.options).map_err(|error| explained(message(), error))
        };
        if !self.is_binder {
            let names = self.edd.as_ref().map(|edd| EddNames::read(reading, edd)).unwrap_or_default();
            let content = content(&self.name, &data);
            return Ok((
                vec![ReadFile { name: self.name.clone(), entry_name: None, content, unreadable: None, names }],
                DiskImage::new(&data, None),
            ));
        }
        let (mut binder, _) = AnyBinder::read(&data, &reading.options).map_err(failed)?;
        let disk = DiskImage::new(&data, Some(Scripts::binder(binder.files_mut())));
        let files = binder
            .files_mut()
            .iter_mut()
            .filter(|entry| is_esd(entry))
            .map(|entry| {
                let entry_name = entry_name(entry);
                let name = entry_name.rsplit_once('.').map_or(entry_name, |(name, _)| name);
                let content = content(entry_name, &entry.bytes);
                ReadFile {
                    name: name.to_owned(),
                    entry_name: Some(entry_name.to_owned()),
                    unreadable: content.is_err().then(|| Arc::from(std::mem::take(&mut entry.bytes))),
                    content,
                    names: EddNames::default(),
                }
            })
            .collect();
        Ok((files, disk))
    }
}

/// Reads the files of a container, unless they were read already. Fails with the reason when it can't be read, also the
/// next time, until the container is loaded again.
pub fn open(cx: &TaskContext, doc: DocId) -> Result<()> {
    loop {
        let wanted = cx.read(|project| {
            let container = project.parts.get::<EsdBank>()?.container(doc)?;
            let version = project.documents().version(doc);
            match &container.contents {
                Contents::Read(_) => Ok(None),
                Contents::Failed(error) => Err(error.clone()),
                Contents::NotRead => Ok(Some((Wanted::new(container, version), Reading::new(project)?))),
            }
        })?;
        let Some((wanted, reading)) = wanted else { return Ok(()) };
        let read = wanted.read(&reading);
        let failed = match &read {
            Ok((files, _)) => files.iter().filter_map(|file| file.content.as_ref().err()).collect(),
            Err(error) => vec![error],
        };
        for error in failed {
            tracing::error!("{error} {}", error.details.as_deref().unwrap_or_default());
        }
        let comments = comments::read(&reading, &wanted.name);

        // Outside of the exclusive lock: a big binder has some 100,000 objects
        let is_des = reading.is_des();
        let read = cx.read(|project| {
            let give_ids = |file: ReadFile| file.into_file(project, doc, is_des);
            Ok(read.map(|(files, disk)| (files.into_iter().map(give_ids).collect::<Vec<_>>(), disk)))
        })?;
        let result = cx.edit(|project| {
            let version = project.documents().version(doc);
            let bank = project.parts.get_mut::<EsdBank>()?;
            let container = bank.containers.get_mut(&doc).ok_or_else(no_container)?;
            if version != wanted.version || !matches!(container.contents, Contents::NotRead) {
                return Ok(None);
            }
            let result = match read {
                Ok((files, disk)) => {
                    container.disk = Some(disk);
                    container.contents = Contents::Read(files.iter().map(|file| file.id).collect());
                    bank.files.extend(files.into_iter().map(|file| (file.id, file)));
                    bank.attach_comments(doc, &comments)
                }
                Err(error) => {
                    container.contents = Contents::Failed(error.clone());
                    Err(error)
                }
            };
            announce_read(project, vec![doc]);
            Ok(Some(result))
        })?;
        // Without one the file can have become another meanwhile
        if let Some(result) = result {
            return result;
        }
    }
}

pub struct EsdEditor;

impl Editor for EsdEditor {
    fn id(&self) -> &'static str {
        EDITOR
    }

    fn available(&self, descriptor: &Descriptor) -> Availability {
        project_model::available(EDITOR, descriptor)
    }

    fn load(&self, cx: &TaskContext) -> Result<()> {
        load(cx)
    }

    fn unload(&self, project: &mut Project) {
        if let Err(error) = unload(project) {
            tracing::error!("The ESD files weren't closed: {error}");
        }
    }

    /// Also containers that are deleted or reverted with the next save, and those with a comment that isn't written yet.
    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        let Ok(bank) = project.parts.get::<EsdBank>() else { return Vec::new() };
        let file = |container: &Container| UnsavedFile {
            editor: EDITOR.to_owned(),
            name: container.path.as_str().to_owned(),
            doc: Some(container.doc),
        };
        unsaved(project, bank).map(file).collect()
    }

    /// Always everything that is unsaved, as in C#.
    fn save(&self, cx: &TaskContext, _scope: SaveScope) -> Result<SaveReport> {
        sb_edit::save(cx, super::pending_files)
    }

    fn mark_unsaved(&self, project: &mut Project) {
        let Ok(bank) = project.parts.get::<EsdBank>() else { return };
        let read: Vec<_> = bank.containers().filter(|container| container.is_read()).map(|c| c.doc).collect();
        for doc in read {
            project.mark_unsaved(doc);
        }
    }

    fn reveal(&self, project: &mut Project, view: u32, objects: &[u32]) {
        // The view can have been closed meanwhile
        if let Err(error) = EsdViews::show(project, view, objects) {
            tracing::debug!("A block isn't shown: {error}");
        }
    }

    /// Follows `select/<container>[/<ESD>[/<machine ID>]]` and `search/<number>`. The page opens a container that isn't
    /// read, because that takes time.
    fn navigate(&self, project: &mut Project, command: &[&str]) -> Result<()> {
        EsdViews::navigate(project, command)
    }

    // `refuse` isn't there on purpose: a save has its own copy of what it writes, so everything can be edited meanwhile.
    // Only what makes and removes whole files waits for it, and does so itself.
}

/// A worker-side snapshot with local object IDs. Opening an editor document is unnecessary for
/// analysis, and binding it to the project would populate every binder in a mod.
pub(crate) fn parse_model(data: &[u8], options: &ReadOptions) -> Result<EsdModel> {
    let mut id = 0;
    let mut next = || {
        id += 1;
        id
    };
    Ok(match Parsed::read(data, options)? {
        Parsed::Esd(esd, compression) => EsdModel::from_esd(&esd, compression, &mut next),
        Parsed::Dlse(esd, origin, compression) => EsdModel::from_dlse(&esd, *origin, compression, &mut next),
    })
}

/// A container copied from another mod. Existing documents and their history must survive.
pub(crate) fn added(project: &mut Project, path: &VfsPath, name: String, is_binder: bool) -> Result<()> {
    let doc = project.open_doc(DocKey::new(EDITOR, path.as_str()), UnsavedRule::Differs)?;
    let container = Container {
        doc,
        path: path.clone(),
        name,
        is_binder,
        kind: kind_of(path),
        origin: Origin::Project,
        in_game: false,
        is_reverting: false,
        contents: Contents::NotRead,
        disk: None,
        edd: None,
        comments: Default::default(),
    };
    let bank = project.parts.get_mut::<EsdBank>()?;
    let at = bank.listed.partition_point(|listed| Container::order(&bank.containers[listed], &container).is_le());
    bank.containers.insert(doc, container);
    bank.listed.insert(at, doc);
    announce_read(project, vec![doc]);
    Ok(())
}
