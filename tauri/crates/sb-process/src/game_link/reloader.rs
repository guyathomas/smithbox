mod watch;

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;
use sb_contract::{DocId, Part, Project, Result};
use sb_project::project_model::{names, FileEntry, FileKind, ProjectModel};

use super::link::{emit, GameLink};
use watch::Watch;

/// Which characters of a project are reloaded in the running game, and whether that happens by itself when their files
/// change (`CharacterReloaderTool.cs`). All editors that show the tool show this one, while in C# each view has a list of
/// its own.
#[derive(Clone)]
pub struct CharacterReloader(Arc<Inner>);

impl Part for CharacterReloader {}

struct Inner {
    link: GameLink,
    doc: DocId,
    characters: OnceLock<Characters>,
    choice: Mutex<Choice>,
}

/// In the order of their names. They have consecutive ids.
pub(super) struct Characters {
    /// The project's folder.
    root: PathBuf,
    first: u32,
    all: Vec<Character>,
}

#[derive(Debug, Clone)]
pub(super) struct Character {
    /// `c1000`
    pub(super) name: String,
    /// Where its files are in the project: those that begin with its name.
    folder: PathBuf,
    /// Its Havok script in the project, if the game has one.
    script: Option<PathBuf>,
}

#[derive(Default)]
struct Choice {
    included: BTreeSet<u32>,
    /// There while files are watched.
    watch: Option<Watch>,
}

impl Characters {
    fn of(project: &Project) -> Result<Self> {
        let model = project.parts.get::<ProjectModel>()?;
        let root = model.files.root();
        let scripts = model.locator.list(FileKind::HavokScripts);
        // One can be there more than once, such as in the folder of a DLC, but it is reloaded by its name
        let mut entries: BTreeMap<&str, &FileEntry> = BTreeMap::new();
        for entry in model.locator.list(FileKind::Characters) {
            entries.entry(&entry.name).or_insert(entry);
        }
        let mut all: Vec<_> = entries
            .into_values()
            .map(|entry| Character {
                name: entry.name.clone(),
                folder: root.join(entry.folder().trim_start_matches('/')),
                script: scripts
                    .iter()
                    .find(|script| is_same(&script.name, &entry.name))
                    .map(|script| root.join(script.path.relative())),
            })
            .collect();
        all.sort_by(|a, b| names::culture_order(&a.name, &b.name));
        Ok(Self { root: root.to_owned(), first: project.ids(all.len() as u32).start, all })
    }

    pub(super) fn ids(&self) -> Range<u32> {
        self.first..self.first + self.all.len() as u32
    }

    pub(super) fn get(&self, id: u32) -> Option<&Character> {
        self.all.get(id.checked_sub(self.first)? as usize)
    }
}

impl Character {
    /// Whether a change of this file changes the character.
    fn has_file(&self, file: &Path) -> bool {
        let (Some(folder), Some(name)) = (file.parent(), file.file_name().and_then(|name| name.to_str())) else {
            return false;
        };
        let is_script = |script: &PathBuf| {
            script.parent() == Some(folder)
                && script.file_name().is_some_and(|script| is_same(&script.to_string_lossy(), name))
        };
        let begins = name.get(..self.name.len()).is_some_and(|start| is_same(start, &self.name));
        (begins && self.folder == folder) || self.script.as_ref().is_some_and(is_script)
    }
}

/// Of two file names, as Windows compares them.
fn is_same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

impl CharacterReloader {
    pub(super) fn new(project: &Project, link: GameLink) -> Self {
        Self(Arc::new(Inner {
            link,
            doc: DocId(project.new_id()),
            characters: OnceLock::new(),
            choice: Mutex::default(),
        }))
    }

    /// Changes with the list and the switch.
    pub(super) fn doc(&self) -> DocId {
        self.0.doc
    }

    /// The characters of the game and the project, from the first time on.
    pub(super) fn characters(&self, project: &Project) -> Result<&Characters> {
        match self.0.characters.get() {
            Some(characters) => Ok(characters),
            None => {
                let characters = Characters::of(project)?;
                Ok(self.0.characters.get_or_init(|| characters))
            }
        }
    }

    pub(super) fn included(&self) -> BTreeSet<u32> {
        self.0.choice.lock().included.clone()
    }

    pub(super) fn included_names(&self) -> Vec<String> {
        let Some(characters) = self.0.characters.get() else { return Vec::new() };
        let choice = self.0.choice.lock();
        choice.included.iter().filter_map(|id| characters.get(*id)).map(|character| character.name.clone()).collect()
    }

    pub(super) fn is_watching(&self) -> bool {
        self.0.choice.lock().watch.is_some()
    }

    /// Puts characters into the list, or takes them out. None: all of them.
    pub(super) fn include(&self, project: &Project, ids: Option<&[u32]>, is_included: bool) -> Result<()> {
        let characters = self.characters(project)?;
        let ids = match ids {
            Some(ids) => ids.iter().copied().filter(|id| characters.get(*id).is_some()).collect(),
            None => characters.ids().collect::<BTreeSet<_>>(),
        };
        let mut choice = self.0.choice.lock();
        match is_included {
            true => choice.included.extend(ids),
            false => choice.included.retain(|id| !ids.contains(id)),
        }
        if let Some(watch) = &choice.watch {
            watch.sync();
        }
        drop(choice);
        emit(project, self.0.doc);
        Ok(())
    }

    /// Turns the watching of files on or off. It is off when a project opens.
    pub(super) fn set_watching(&self, project: &Project, watches: bool) -> Result<()> {
        self.characters(project)?;
        let mut choice = self.0.choice.lock();
        if choice.watch.is_some() == watches {
            return Ok(());
        }
        choice.watch = watches.then(|| Watch::start(self)).transpose()?;
        drop(choice);
        emit(project, self.0.doc);
        Ok(())
    }
}

impl CharacterReloader {
    /// Of the included characters and their scripts, with the folders that these are in.
    fn folders(&self) -> BTreeSet<PathBuf> {
        let Some(characters) = self.0.characters.get() else { return BTreeSet::new() };
        let included = self.included();
        let included = included.iter().filter_map(|id| characters.get(*id));
        let in_project = |folder: &&Path| folder.starts_with(&characters.root);
        included
            .flat_map(|character| {
                [Some(character.folder.as_path()), character.script.as_deref().and_then(Path::parent)]
            })
            .flatten()
            .flat_map(|folder| folder.ancestors().take_while(in_project))
            .map(Path::to_owned)
            .collect()
    }

    /// The included characters that this file belongs to.
    fn owners(&self, file: &Path) -> Vec<u32> {
        let Some(characters) = self.0.characters.get() else { return Vec::new() };
        let is_owner = |id: &u32| characters.get(*id).is_some_and(|character| character.has_file(file));
        self.included().into_iter().filter(is_owner).collect()
    }
}
