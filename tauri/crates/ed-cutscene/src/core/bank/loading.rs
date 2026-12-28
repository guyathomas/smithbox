//! Finding the cutscenes and reading them, and the editor as the host knows it.

use std::sync::Arc;

use indexmap::IndexMap;
use sb_containers::{Game, ReadOptions};
use sb_contract::event::{Cause, DocChanged};
use sb_contract::{
    AppError, Availability, ChangedIds, Descriptor, DocId, Editor, Event, Project, Result, SaveReport, SaveScope,
    TaskContext, UnsavedFile,
};
use sb_edit::{wait_for_saves, DocKey, Edit, UnsavedRule};
use sb_project::project_model::{self, containers_game, read_options, ProjectModel};
use sb_project::vfs::{Text, VfsPath};
use sb_scripts::mqb::Mqb;
use sb_settings::{Assets, Settings};

use super::binder::{AnyBinder, HavokEntries, Stored};
use super::cutscenes::{no_cutscene, sort_key, unsaved};
use super::{explained, text, text_of, Contents, Cutscene, CutsceneBank, Origin, EDITOR};
use crate::core::camera::{keys_path, parse, CameraKeys};
use crate::core::meta::Meta;
use crate::core::{Content, HavokFile};
use crate::ui::CutsceneViews;

const EXTENSIONS: [&str; 2] = ["cutscenebnd", "remobnd"];

/// What files are read with.
pub(super) struct Reading {
    pub model: ProjectModel,
    pub game: Game,
    pub options: ReadOptions,
    pub text: Text,
}

/// A cutscene before it gets its ids.
struct ReadCutscene {
    mqb: Mqb,
    havok: IndexMap<String, HavokFile>,
    keys: Vec<(String, Arc<CameraKeys>)>,
    stored: Arc<Stored>,
    /// It has to be saved so that the game can read it.
    is_repaired: bool,
}

impl Reading {
    pub fn new(project: &Project) -> Result<Self> {
        let model = project.parts.get::<ProjectModel>()?.clone();
        let game = containers_game(model.descriptor.project_type)?;
        let options = read_options(game, &project.shared.get::<Settings>());
        Ok(Self { model, game, options, text: text_of(project) })
    }

    /// The project's file, or else the game's.
    pub fn data(&self, path: &VfsPath) -> Result<Vec<u8>> {
        let missing = || AppError::not_found(format!("{path} could not be read."));
        Ok(self.model.files.fs().try_read(path)?.ok_or_else(missing)?.to_vec())
    }

    /// Of a binder that isn't read as a whole.
    pub fn mqb(&self, data: &[u8]) -> Result<Mqb> {
        AnyBinder::read(data, self.game, &self.options)?.0.mqb(&self.options)
    }

    fn cutscene(&self, path: &VfsPath, name: &str) -> Result<ReadCutscene> {
        let (binder, _, is_repaired) = AnyBinder::read(&self.data(path)?, self.game, &self.options)?;
        let is_own = self.model.files.project().exists(path);
        let of_game = if is_own { self.of_game(path) } else { None };
        let path = keys_path(name)?;
        let data = self.model.files.project().try_read(&path)?;
        let keys = data.as_deref().map(|bytes| self.keys(&path, bytes)).unwrap_or_default();
        let stored = Arc::new(binder.stored(binder.havok(&self.options)?, data)?);
        let files = stored.havok.iter().map(|(key, (working, compression))| {
            let (key, working, compression) = (key.clone(), working.clone(), *compression);
            let base = of_game.as_ref().and_then(|files| files.get(&key)).map(|(bytes, _)| bytes.clone());
            // Without the project's file it is the game's
            let has_own_base = base.is_some() || !is_own;
            (key, HavokFile { base: base.unwrap_or_else(|| working.clone()), working, has_own_base, compression })
        });
        let havok = files.collect();
        Ok(ReadCutscene { mqb: binder.mqb(&self.options)?, havok, keys, stored, is_repaired })
    }

    /// The Havok files of the game's own copy. `None` if it has none.
    fn of_game(&self, path: &VfsPath) -> Option<HavokEntries> {
        let read = || -> Result<_> {
            let Some(data) = self.model.files.vanilla().try_read(path)? else { return Ok(None) };
            AnyBinder::read(&data, self.game, &self.options)?.0.havok(&self.options).map(Some)
        };
        read().unwrap_or_else(|error| {
            tracing::error!("{} {error}", (self.text)("CUTSCENE_Vanilla_Read_Failed", &[path.as_str()]));
            None
        })
    }

    /// The camera keys of a cutscene. A file that can't be read is none.
    fn keys(&self, path: &VfsPath, data: &[u8]) -> Vec<(String, Arc<CameraKeys>)> {
        parse(data).unwrap_or_else(|error| {
            tracing::error!("{} {error}", (self.text)("CUTSCENE_Keys_Load_Failed", &[path.as_str()]));
            Vec::new()
        })
    }
}

impl ReadCutscene {
    fn into_content(self, project: &Project) -> Content {
        let mut content = Content::new(self.mqb, &mut || project.new_id());
        content.havok = Arc::new(self.havok);
        let cameras = Arc::make_mut(&mut content.cameras);
        for (id, keys) in self.keys {
            cameras.baked.insert(id.to_ascii_lowercase());
            cameras.set(&id, Some(keys));
        }
        content
    }
}

/// Lists the cutscenes of the project and its game. A second call replaces everything, also what is unsaved.
pub fn load(cx: &TaskContext) -> Result<()> {
    wait_for_saves(cx)?;
    let reading = cx.read(Reading::new)?;
    let skipped = |pattern: &str| tracing::error!("{}", (reading.text)("CUTSCENE_Meta_Pattern_FAIL", &[pattern]));
    let path = Assets::path("CUTSCENE/MQB Meta.json");
    let meta = Meta::load(&path, skipped).unwrap_or_else(|error| {
        let path = path.display().to_string();
        tracing::error!("{} {error}", (reading.text)("CUTSCENE_Meta_Load_FAIL", &[&path]));
        Meta::default()
    });
    let mut found = IndexMap::new();
    for entry in reading.model.locator.files() {
        if EXTENSIONS.contains(&&*entry.extension) {
            found.entry(sort_key(&entry.name)).or_insert(entry);
        }
    }
    found.sort_keys();
    cx.edit(|project| {
        if project.is_saving() {
            return Err(being_saved());
        }
        unload(project)?;
        let mut bank = CutsceneBank { meta: Arc::new(meta), ..CutsceneBank::default() };
        let files = &reading.model.files;
        for entry in found.into_values() {
            let doc = project.open_doc(DocKey::new(EDITOR, entry.path.as_str()), UnsavedRule::Differs)?;
            let cutscene = Cutscene {
                doc,
                path: entry.path.clone(),
                name: entry.name.clone(),
                origin: if files.project().exists(&entry.path) { Origin::Project } else { Origin::Game },
                in_game: files.vanilla().exists(&entry.path),
                is_reverting: false,
                contents: Contents::NotRead,
                as_read: None,
                stored: None,
            };
            bank.listed.push(doc);
            bank.cutscenes.insert(doc, cutscene);
        }
        tracing::info!("{}", text(project, "CUTSCENE_Data_Setup_PASS", &[&bank.listed.len()]));
        project.parts.insert(bank);
        project.parts.insert(CutsceneViews::default());
        announce_read(project, Vec::new());
        Ok(())
    })
}

pub(super) fn being_saved() -> AppError {
    AppError::conflict("The cutscenes are being saved")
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

/// Closes the cutscenes with all that is unsaved in them. Undo steps that touched them are dropped.
pub fn unload(project: &mut Project) -> Result<()> {
    let open: Vec<_> = project.documents().of(EDITOR).map(|(doc, _)| doc).collect();
    for doc in open {
        project.close_doc(doc)?;
    }
    project.parts.remove::<CutsceneBank>();
    project.parts.remove::<CutsceneViews>();
    Ok(())
}

/// Reads a cutscene, unless it was read already. Fails with the reason when it can't be read, also the next time.
///
/// One that is about to be reverted can only be read when it is the game's again.
pub fn open(cx: &TaskContext, doc: DocId) -> Result<()> {
    loop {
        let wanted = cx.read(|project| {
            let cutscene = project.parts.get::<CutsceneBank>()?.cutscene(doc)?;
            let version = project.documents().version(doc);
            match &cutscene.contents {
                Contents::Read(_) => Ok(None),
                Contents::Failed(error) => Err(error.clone()),
                Contents::NotRead if cutscene.is_reverting => {
                    Err(AppError::refused(text(project, "CUTSCENE_File_Pending_Revert", &[])))
                }
                Contents::NotRead => {
                    Ok(Some((cutscene.path.clone(), cutscene.name.clone(), version, Reading::new(project)?)))
                }
            }
        })?;
        let Some((path, name, version, reading)) = wanted else { return Ok(()) };
        let read = reading.cutscene(&path, &name).map_err(|error| {
            let error = explained((reading.text)("CUTSCENE_File_Load_Failed", &[path.as_str()]), error);
            tracing::error!("{error} {}", error.details.as_deref().unwrap_or_default());
            error
        });
        // Not under the exclusive lock, because a cutscene has thousands of events
        let read = cx.read(|project| {
            Ok(read.map(|read| {
                let is_repaired = read.is_repaired;
                let stored = read.stored.clone();
                (Arc::new(read.into_content(project)), stored, is_repaired)
            }))
        })?;
        let result = cx.edit(|project| {
            let now = project.documents().version(doc);
            let bank = project.parts.get_mut::<CutsceneBank>()?;
            let cutscene = bank.cutscenes.get_mut(&doc).ok_or_else(no_cutscene)?;
            if now != version || cutscene.is_reverting || !matches!(cutscene.contents, Contents::NotRead) {
                return Ok(None);
            }
            let result = match read {
                Ok((content, stored, is_repaired)) => {
                    cutscene.stored = Some(stored);
                    cutscene.as_read = Some(content.clone());
                    cutscene.contents = Contents::Read(content);
                    if is_repaired {
                        project.mark_unsaved(doc);
                        tracing::warn!("{}", (reading.text)("CUTSCENE_File_Repaired", &[path.as_str()]));
                    }
                    Ok(())
                }
                Err(error) => {
                    cutscene.contents = Contents::Failed(error.clone());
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

pub struct CutsceneEditor;

impl Editor for CutsceneEditor {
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
            tracing::error!("The cutscenes weren't closed: {error}");
        }
    }

    /// Also cutscenes that are deleted or reverted with the next save.
    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        let Ok(bank) = project.parts.get::<CutsceneBank>() else { return Vec::new() };
        let has_changes = |cutscene: &&Cutscene| !cutscene.is_as_in_game();
        let file = |cutscene: &Cutscene| UnsavedFile {
            editor: EDITOR.to_owned(),
            name: cutscene.path.as_str().to_owned(),
            doc: Some(cutscene.doc),
        };
        unsaved(project, bank).filter(has_changes).map(file).collect()
    }

    /// Always everything that is unsaved, as in C#.
    fn save(&self, cx: &TaskContext, _scope: SaveScope) -> Result<SaveReport> {
        sb_edit::save(cx, super::pending_files)
    }

    fn mark_unsaved(&self, project: &mut Project) {
        let Ok(bank) = project.parts.get::<CutsceneBank>() else { return };
        let read: Vec<_> = bank.cutscenes().filter(|cutscene| cutscene.content().is_some()).map(|c| c.doc).collect();
        for doc in read {
            project.mark_unsaved(doc);
        }
    }

    fn navigate(&self, project: &mut Project, command: &[&str]) -> Result<()> {
        CutsceneViews::navigate(project, command)
    }

    // `refuse` isn't there on purpose: a save has its own copy of what it writes, so
    // everything can be edited meanwhile. Only what makes and removes whole cutscenes waits for it, and does so itself.
}
