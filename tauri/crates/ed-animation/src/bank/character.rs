//! An open character, object or asset as its files have it.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use sb_clip::editable::EditableClip;
use sb_containers::ReadOptions;
use sb_contract::{AppError, Project, ProjectType, Result};
use sb_project::project_model::{containers_game, read_options, FileEntry, FileKind, Locator, ProjectModel};
use sb_project::vfs::{FileSystem, ProjectFiles, VfsPath};
use sb_resources::animation_data::{
    AnimatedModel, AnimationPackage, AnimationReader, GameBinder, ModelKind, ReadError, SkeletonData,
};
use sb_settings::{Localization, Settings};

use crate::names::{animation_id, animation_name};

/// The animation IDs of the later games' files are this much above those of their clips.
const FIRST_ANIMATION: i64 = 1_000_000_000;

/// How the files of a game are read. Cheap to clone, for a task.
#[derive(Debug, Clone)]
pub struct GameFormat {
    pub game: ProjectType,
    pub options: ReadOptions,
    pub reader: AnimationReader,
    pub words: Arc<Localization>,
}

impl GameFormat {
    pub fn new(game: ProjectType, settings: &Settings, words: Arc<Localization>) -> Result<Self> {
        let options = read_options(containers_game(game)?, settings);
        Ok(Self { game, options, reader: AnimationReader::new(game, options)?, words })
    }
}

/// What opening and exporting need of a project.
#[derive(Clone)]
pub(crate) struct Source {
    pub format: GameFormat,
    pub files: ProjectFiles,
    pub locator: Locator,
}

impl Source {
    pub fn of(project: &Project) -> Result<Self> {
        let model = project.parts.get::<ProjectModel>()?;
        let settings = project.shared.get::<Settings>();
        let format = GameFormat::new(model.descriptor.project_type, &settings, project.shared.get())?;
        Ok(Self { format, files: model.files.clone(), locator: model.locator.clone() })
    }
}

/// A clip of a character and the file it is or will be in.
#[derive(Debug)]
pub struct ClipSource {
    /// An id of the project. A clip keeps it when its character is opened again.
    pub id: u32,
    /// The name of its file without the extension, such as `a000_003000`.
    pub name: String,
    /// As time acts and behaviors have it, with the category.
    pub animation_id: i64,
    /// The ID of its file in the anibnd.
    pub binder_id: i32,
    /// The anibnd, or for an object or asset the container that it is in.
    pub binder: VfsPath,
    pub file_name: String,
    pub(super) origin: Origin,
    /// The clip as the files of the project had it when the character was opened.
    pub(super) saved: OnceLock<Option<Arc<EditableClip>>>,
    vanilla: OnceLock<Option<Arc<EditableClip>>>,
}

/// Where the content of a clip comes from.
#[derive(Debug, Clone)]
pub(super) enum Origin {
    /// An animation of the package.
    File(usize),
    /// A clip that isn't in the anibnd yet. The file of another one has its binding and settings, which is never new itself.
    New(Arc<ClipSource>),
}

impl ClipSource {
    /// Whether it isn't in the anibnd yet.
    pub fn is_new(&self) -> bool {
        matches!(self.origin, Origin::New(_))
    }

    /// The clip that a new one was made from.
    pub fn template(&self) -> Option<&Arc<ClipSource>> {
        match &self.origin {
            Origin::File(_) => None,
            Origin::New(template) => Some(template),
        }
    }

    /// Itself, or the clip that it was made from.
    pub(super) fn in_file(&self) -> &ClipSource {
        self.template().map_or(self, |template| template)
    }

    /// A new clip in the anibnd of another one.
    pub(super) fn made_from(template: &Arc<ClipSource>, id: u32, game: ProjectType, animation: i64) -> Self {
        let root = template.template().unwrap_or(template);
        let name = animation_name(game, animation);
        Self {
            id,
            animation_id: animation,
            // Whatever the IDs of files begin with in the game
            binder_id: (i64::from(root.binder_id) - root.animation_id + animation) as i32,
            binder: root.binder.clone(),
            file_name: replaced(&root.file_name, &root.name, &name),
            name,
            origin: Origin::New(root.clone()),
            saved: OnceLock::new(),
            vanilla: OnceLock::new(),
        }
    }
}

/// `...\a000_003000.hkx` with another name.
fn replaced(file: &str, old: &str, new: &str) -> String {
    match file.to_ascii_lowercase().rfind(&old.to_ascii_lowercase()).filter(|_| !old.is_empty()) {
        Some(at) => format!("{}{new}{}", &file[..at], &file[at + old.len()..]),
        None => format!("{new}.hkx"),
    }
}

/// A character, object or asset with its clips as its files have them. It never changes: what is edited is in
/// [`OpenCharacter`](super::OpenCharacter).
#[derive(Debug)]
pub struct AnimationCharacter {
    pub name: String,
    pub kind: ModelKind,
    /// The character whose animations it plays: itself, or the one it is a variant of.
    pub set: String,
    /// The file with the model. A character can have none.
    pub container: Option<VfsPath>,
    pub package: AnimationPackage,
    /// The anibnds, or the container of an object or asset.
    pub binders: Vec<VfsPath>,
    /// The animations that its behaviors name. `None` without behaviors.
    pub behavior_clips: Option<HashSet<i64>>,
    pub(super) format: GameFormat,
}

impl AnimationCharacter {
    /// Reads it, but not its clips. `None` if it has none, or no skeleton for them.
    pub(crate) fn read(
        files: &dyn FileSystem,
        format: &GameFormat,
        name: &str,
        kind: ModelKind,
        container: Option<VfsPath>,
    ) -> Result<Option<Self>> {
        // The anibnds of a character are beside its chrbnd, also if it has none
        let beside = match &container {
            Some(container) => container.clone(),
            None => VfsPath::new(&format!("/chr/{name}.chrbnd.dcx"))?,
        };
        let model = AnimatedModel { kind, name, container: &beside, animation_source: None };
        let Some(package) = AnimationPackage::load(files, format.game, &format.options, &model)? else {
            return Ok(None);
        };
        Ok(Some(Self {
            name: name.to_owned(),
            kind,
            set: package.source_model().to_owned(),
            container,
            binders: package.binders().map(|(path, _)| path.clone()).collect(),
            package,
            behavior_clips: None,
            format: format.clone(),
        }))
    }

    pub fn game(&self) -> ProjectType {
        self.format.game
    }

    pub fn skeleton(&self) -> &Arc<SkeletonData> {
        self.package.skeleton()
    }

    /// The clips of its files by their animation IDs. `id` gives the id of each by its name.
    pub(super) fn clips(&self, mut id: impl FnMut(&str) -> u32) -> Vec<Arc<ClipSource>> {
        // Of several files with an ID the first one counts
        let mut places = HashMap::new();
        for (path, binder) in self.package.binders() {
            for file in binder.files() {
                places.entry(file.id).or_insert_with(|| (path, file.name.as_deref().unwrap_or_default()));
            }
        }
        let clip = |(index, entry): (usize, &sb_resources::animation_data::AnimationEntry)| {
            let (path, file_name) = places.get(&entry.id)?;
            let animation = animation_id(self.format.game, &entry.name);
            Some(Arc::new(ClipSource {
                id: id(&entry.name),
                name: entry.name.clone(),
                animation_id: animation.unwrap_or(i64::from(entry.id) % FIRST_ANIMATION),
                binder_id: entry.id,
                binder: (*path).clone(),
                file_name: (*file_name).to_owned(),
                origin: Origin::File(index),
                saved: OnceLock::new(),
                vanilla: OnceLock::new(),
            }))
        };
        let mut clips: Vec<_> = self.package.animations().iter().enumerate().filter_map(clip).collect();
        clips.sort_by_key(|clip| clip.animation_id);
        clips
    }

    /// Its clips, for a character that isn't opened in the editor.
    pub(crate) fn clips_alone(&self) -> Vec<Arc<ClipSource>> {
        let mut next = 0..;
        self.clips(|_| next.next().unwrap_or_default())
    }

    /// The clip as the project's files have it, decoded when it is first asked for. That takes a while, so don't lock the project
    /// meanwhile. `None` for a new clip and one that can't be decoded; an error is in the log once.
    pub fn saved_clip(&self, source: &ClipSource) -> Option<Arc<EditableClip>> {
        let Origin::File(index) = source.origin else { return None };
        let read = || {
            let read =
                || -> Result<_, ReadError> { self.decode(&self.package.file(index).map_err(sb_io_error)?, index) };
            self.logged(read(), "ANIM_Clip_Read_Failed", source)
        };
        source.saved.get_or_init(read).clone()
    }

    /// The clip as the game's files have it, or for a new one that which it was made from. `None` if the game doesn't have it.
    pub fn vanilla_clip(&self, source: &ClipSource, files: &ProjectFiles) -> Option<Arc<EditableClip>> {
        let source = source.in_file();
        let Origin::File(index) = source.origin else { return None };
        let read = || {
            let read = || -> Result<_, ReadError> {
                let Some(binder) = self.open_binder(files.vanilla(), &source.binder).map_err(sb_io_error)? else {
                    return Ok(None);
                };
                let Some(file) = binder.file(source.binder_id) else { return Ok(None) };
                self.decode(&binder.read_file(file)?, index)
            };
            self.logged(read(), "ANIM_Compare_Vanilla_Failed", source)
        };
        source.vanilla.get_or_init(read).clone()
    }

    /// `index` is the animation of the package whose compendium counts.
    fn decode(&self, data: &[u8], index: usize) -> Result<Option<Arc<EditableClip>>, ReadError> {
        let clip = EditableClip::read(&self.format.reader, data, self.package.compendium(index), self.skeleton())?;
        Ok(clip.map(Arc::new))
    }

    fn logged<T>(&self, result: Result<Option<T>, ReadError>, key: &str, source: &ClipSource) -> Option<T> {
        result.unwrap_or_else(|error| {
            let message = self.format.words.format(key, &[&source.name.as_str()]);
            let error = AppError::from(error);
            tracing::error!(priority = "high", details = %error, "{message}");
            None
        })
    }

    /// The anibnd at a path, of an object or asset the one in its container. `None` when it isn't there.
    pub(crate) fn open_binder(&self, files: &dyn FileSystem, path: &VfsPath) -> Result<Option<GameBinder>> {
        let GameFormat { game, options, .. } = &self.format;
        let Some(data) = files.try_read(path)? else { return Ok(None) };
        let data = sb_containers::unwrap_dcx(&data, options)?.0.into_owned();
        let binder = GameBinder::open(*game, data, options)?;
        if self.kind == ModelKind::Character {
            return Ok(Some(binder));
        }
        let Some(file) = binder.nested_anibnd(&self.name) else { return Ok(None) };
        Ok(Some(GameBinder::open(*game, binder.read_file(file)?.into_owned(), options)?))
    }
}

fn sb_io_error(error: AppError) -> ReadError {
    ReadError::Failed(sb_io::Error::invalid_data(error.to_string()))
}

/// The characters with an anibnd, by their IDs: `c0000`.
pub fn characters(locator: &Locator) -> Vec<String> {
    let is_anibnd = |entry: &&FileEntry| {
        &*entry.extension == "anibnd" && entry.path.as_str().to_ascii_lowercase().starts_with("/chr/")
    };
    let names = locator.files().iter().filter(is_anibnd).filter_map(|entry| crate::names::character_of(&entry.name));
    let names: std::collections::BTreeSet<_> = names.collect();
    names.into_iter().collect()
}

/// The chrbnd of a character, or the container of an object or asset.
pub(super) fn container_of(locator: &Locator, name: &str, kind: ModelKind) -> Option<VfsPath> {
    let is_named = |entry: &&FileEntry| entry.name.eq_ignore_ascii_case(name);
    let entry = match kind {
        ModelKind::Character => locator.files().iter().find(|entry| &*entry.extension == "chrbnd" && is_named(entry)),
        ModelKind::Asset => locator.list(FileKind::Assets).iter().find(is_named),
    };
    entry.map(|entry| entry.path.clone())
}

/// What a name is of, for links, which only have the name.
pub fn kind_of(locator: &Locator, name: &str) -> ModelKind {
    let is_asset = || container_of(locator, name, ModelKind::Asset).is_some();
    if !characters(locator).iter().any(|other| other.eq_ignore_ascii_case(name)) && is_asset() {
        ModelKind::Asset
    } else {
        ModelKind::Character
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_name_goes_where_the_old_one_was_last() {
        let file = r"N:\FDP\a000_003000\hkx\A000_003000.hkx";
        assert_eq!(replaced(file, "a000_003000", "a001_000001"), r"N:\FDP\a000_003000\hkx\a001_000001.hkx");
        assert_eq!(replaced("other.hkx", "a000_003000", "a001_000001"), "a001_000001.hkx");
    }
}
