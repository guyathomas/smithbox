use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use sb_containers::{DcxType, Game, ReadOptions};
use sb_contract::{AppError, InFile, Project, Result};
use sb_havok::{HavokCompendium, HavokDocument, HavokProfile};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::{containers_game, read_options, ProjectModel};
use sb_project::vfs::{FileSystem, ProjectFiles, Text, VfsPath};
use sb_settings::localization::Argument;
use sb_settings::{Localization, Settings};

use super::category::is_behavior_graph;
use super::container::{read_document, Container};

/// Reads the project's and the game's Havok files as they are on the disk, without the bank. It holds no lock of the
/// project, so take one with [`Source::of`] and read in a task.
#[derive(Clone)]
pub struct Source {
    pub(super) files: ProjectFiles,
    pub(super) options: ReadOptions,
    pub(super) profile: &'static HavokProfile,
    pub(super) game: Game,
    pub(super) text: Text,
}

/// Whose file it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum From {
    /// The project's, or the game's when the project has none.
    Project,
    /// Always the game's.
    Game,
}

impl Source {
    /// `Unsupported` for a game whose Havok files can't be read.
    pub fn of(project: &Project) -> Result<Self> {
        let model = project.parts.get::<ProjectModel>()?;
        let game = model.descriptor.project_type;
        let settings = project.shared.get::<Settings>();
        let profile = HavokProfile::from_game(&game.to_string());
        let profile =
            profile.ok_or_else(|| AppError::unsupported(format!("The Havok files of {game} can't be read")))?;
        let localization = project.shared.get::<Localization>();
        let containers_game = containers_game(game)?;
        Ok(Self {
            files: model.files.clone(),
            options: read_options(containers_game, &settings),
            profile,
            game: containers_game,
            text: Arc::new(move |key, arguments| {
                let arguments: Vec<_> = arguments.iter().map(|argument| argument as &dyn Argument).collect();
                localization.format(key, &arguments)
            }),
        })
    }

    pub fn profile(&self) -> &'static HavokProfile {
        self.profile
    }

    pub(crate) fn files(&self) -> &ProjectFiles {
        &self.files
    }

    pub(crate) fn options(&self) -> &ReadOptions {
        &self.options
    }

    /// Texts in the user's language.
    pub(crate) fn text(&self) -> &Text {
        &self.text
    }

    fn system(&self, from: From) -> &dyn FileSystem {
        match from {
            From::Project => self.files.fs(),
            From::Game => self.files.vanilla(),
        }
    }

    /// An error with the text of a localization key before it.
    pub(super) fn explain(&self, key: &str, argument: &str, error: impl Into<AppError>) -> AppError {
        let error = error.into();
        AppError { message: format!("{}: {}", (self.text)(key, &[argument]), error.message), ..error }
    }

    /// `None` when there is no such file.
    pub(super) fn container(&self, from: From, binder: &VfsPath) -> Result<Option<Container>> {
        let read = Container::read(self.system(from), binder, &self.options);
        read.map_err(|error| self.explain("EDITOR_Data_Failed_Read_Container", binder.as_str(), error))
    }

    pub(super) fn existing_container(&self, from: From, binder: &VfsPath) -> Result<Container> {
        self.container(from, binder)?
            .ok_or_else(|| AppError::not_found((self.text)("EDITOR_Data_Failed_Locate_Container", &[binder.as_str()])))
    }

    fn document(
        &self,
        container: &Container,
        file: &str,
        fallback: impl FnOnce() -> Result<Option<Arc<HavokCompendium>>>,
    ) -> Result<Option<HavokDocument>> {
        let Some(entry) = container.find(file) else { return Ok(None) };
        let compendium = || match container.compendium(self.profile, &self.options)? {
            Some(compendium) => Ok(Some(compendium)),
            None => fallback(),
        };
        read_document(&entry.bytes, self.profile, &self.options, compendium).in_file(file).map(Some)
    }

    /// The names of the files in a binder.
    pub fn file_names(&self, from: From, binder: &VfsPath) -> Result<Vec<String>> {
        let container = self.existing_container(from, binder)?;
        Ok(container.files().iter().map(|file| file.name.clone().unwrap_or_default()).collect())
    }

    /// A file of a binder as it is saved: `None` when there is no such binder or file. One with the same name in another
    /// folder of the binder counts too, unless there is one with exactly this name.
    pub fn read(&self, from: From, binder: &VfsPath, file: &str) -> Result<Option<HavokDocument>> {
        match self.container(from, binder)? {
            Some(container) => self.document(&container, file, || Ok(None)),
            None => Ok(None),
        }
    }

    /// The game's file with the name of one of the project, in the same folder: the one that its status compares it with. Upper and
    /// lower case are the same in it. For C# they aren't when it reads the file, so that it says of one that it differs from the
    /// game's, but that this can't be read.
    pub(super) fn read_original(&self, binder: &VfsPath, file: &str) -> Result<Option<HavokDocument>> {
        let Some(container) = self.container(From::Game, binder)? else { return Ok(None) };
        let wanted = to_lower_invariant(file);
        let mut names = container.files().iter().filter_map(|file| file.name.as_deref());
        match names.find(|name| to_lower_invariant(name) == wanted) {
            Some(name) => self.document(&container, name, || Ok(None)),
            None => Ok(None),
        }
    }

    /// A Havok file outside of the project: a loose one, or `file` of a binder. When its types are in a compendium that it
    /// doesn't come with, that of `compendium`, a binder of the project, is used (`HavokBank.ReadExternalDocument`).
    pub fn read_external(
        &self,
        path: &Path,
        file: &str,
        compendium: Option<&VfsPath>,
    ) -> Result<Option<HavokDocument>> {
        let fallback = || {
            let container = compendium.map(|binder| self.container(From::Project, binder)).transpose()?.flatten();
            let compendium =
                container.map(|container| container.compendium(self.profile, &self.options)).transpose()?;
            Ok(compendium.flatten())
        };
        let container = self.external(path)?;
        let only = match &container {
            Container::Loose(files) => files.first().and_then(|file| file.name.as_deref()),
            _ => None,
        };
        self.document(&container, only.unwrap_or(file), fallback).in_file(path)
    }

    fn external(&self, path: &Path) -> Result<Container> {
        let data = std::fs::read(path).in_file(path)?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        Container::from_any(&data, &name, &self.options).in_file(path)
    }

    /// The behavior graphs in a binder outside of the project, or the name of a loose file.
    pub fn external_behaviors(&self, path: &Path) -> Result<Vec<String>> {
        let container = self.external(path).map_err(|error| {
            let message = (self.text)(
                "HAVOK_Data_Failed_to_List_External_Behaviors",
                &[&path.display().to_string(), &error.message],
            );
            AppError { message, ..error }
        })?;
        let is_loose = matches!(container, Container::Loose(_));
        let names = container.files().iter().filter_map(|file| file.name.clone());
        Ok(names.filter(|name| is_loose || is_behavior_graph(name)).collect())
    }

    /// Reads the saved behavior graphs of a binder one after another (`HavokBank.ReadStoredBehaviorFiles`). `include` is asked
    /// for each name. With `only_changed` those that are the same in the game are left out.
    ///
    /// An error of `visit` ends it. The answer is what couldn't be read.
    pub fn visit_behaviors(
        &self,
        binder: &VfsPath,
        only_changed: bool,
        include: impl Fn(&str) -> bool,
        mut visit: impl FnMut(&str, HavokDocument) -> Result<()>,
    ) -> Result<Vec<(String, AppError)>> {
        let mut failed = Vec::new();
        let Some(container) = self.container(From::Project, binder)? else { return Ok(failed) };
        let game = if only_changed { self.container(From::Game, binder)? } else { None };
        let originals = game.as_ref().map(originals).unwrap_or_default();
        let mut compendium = None;
        for file in container.files() {
            let name = file.name.as_deref().unwrap_or_default();
            if !is_behavior_graph(name)
                || !include(name)
                || originals.get(&to_lower_invariant(name)).is_some_and(|original| *original == file.bytes)
            {
                continue;
            }
            // Read once for all files
            let shared = || match &compendium {
                Some(compendium) => Ok(Option::clone(compendium)),
                None => {
                    let read = container.compendium(self.profile, &self.options)?;
                    Ok(compendium.insert(read).clone())
                }
            };
            match read_document(&file.bytes, self.profile, &self.options, shared) {
                Ok(document) => visit(name, document)?,
                Err(error) => failed.push((name.to_owned(), error)),
            }
        }
        Ok(failed)
    }

    /// The compression that the game uses for Havok files, when there is no other to go by.
    pub(super) fn default_compression(&self) -> DcxType {
        match self.game {
            Game::Ac6 => DcxType::DcxKrakMax,
            Game::Ds1 | Game::Ds1r | Game::Ds2 | Game::Ds2s => DcxType::DcxDflt10000_24_9,
            Game::Ds3 | Game::Bb => DcxType::DcxDflt10000_44_9,
            Game::Sdt => DcxType::DcxDflt11000_44_9,
            Game::Des => DcxType::DcxEdge,
            _ => DcxType::DcxKrak,
        }
    }

    /// The compression of a file, if it has one.
    pub(super) fn compression_of(&self, data: &[u8]) -> Option<DcxType> {
        let is_known = |kind: &DcxType| !matches!(kind, DcxType::None | DcxType::Unknown | DcxType::Zlib);
        sb_containers::unwrap_dcx(data, &self.options).ok().map(|(_, kind)| kind).filter(is_known)
    }
}

/// The contents of a binder's files by their names in lower case. Of several with one name it is the first.
pub(super) fn originals(container: &Container) -> HashMap<String, &[u8]> {
    let mut found = HashMap::with_capacity(container.files().len());
    for file in container.files() {
        found.entry(to_lower_invariant(file.name.as_deref().unwrap_or_default())).or_insert(&*file.bytes);
    }
    found
}
