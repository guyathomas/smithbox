use std::path::{Path, PathBuf};
use std::sync::Arc;

use sb_contract::{AppError, Part, ProjectType, Result, TaskContext};
use sb_core::app_host::{log_warning, prepare_oodle, text, Projects};
use sb_project::project_model::{detect_games, AliasType, Aliases, ProjectModel};
use sb_project::vfs::{open_game, FileSystem, OpenOptions, ProjectFiles, VfsPath};
use sb_resources::animation_data::{is_supported_game, ModelKind};
use sb_settings::{Assets, Localization, Settings};

use crate::bank::{AnimationCharacter, ClipSource, GameFormat};

/// Where clips are taken from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RetargetSource {
    /// The project itself, as its files are.
    Current,
    /// Another project of the list, by its guid.
    Project(String),
    /// A game as it was installed.
    Game(ProjectType),
}

enum SourceFiles {
    Project(ProjectFiles),
    Game(Arc<dyn FileSystem>),
}

impl SourceFiles {
    fn fs(&self) -> &dyn FileSystem {
        match self {
            Self::Project(files) => files.fs(),
            Self::Game(files) => &**files,
        }
    }
}

/// The characters of a source.
pub struct RetargetProject {
    pub source: RetargetSource,
    pub game: ProjectType,
    files: SourceFiles,
    aliases: Aliases,
    /// `c0000`, by ID.
    pub characters: Vec<String>,
}

/// A character of a source with its clips, which are decoded when they are asked for.
pub struct RetargetCharacter {
    pub project: Arc<RetargetProject>,
    pub character: AnimationCharacter,
    /// By animation ID. Their ids are only for this character.
    pub clips: Vec<Arc<ClipSource>>,
}

/// The source that is in use. A part of the project, once one was opened.
#[derive(Clone, Default)]
pub struct RetargetSources {
    pub project: Option<Arc<RetargetProject>>,
    pub character: Option<Arc<RetargetCharacter>>,
}

impl Part for RetargetSources {}

impl RetargetProject {
    pub fn character_name(&self, character: &str) -> Option<&str> {
        self.aliases.name(AliasType::Characters, character)
    }

    /// The name that the source has for a clip of a character.
    pub fn clip_name(&self, character: &str, clip: &str) -> Option<&str> {
        self.aliases.animation(Some(character), clip)
    }
}

/// The games that can be read and are there: those that Steam has installed, or else in the folder of a project of the list. Looks
/// through Steam's files.
pub fn vanilla_games(projects: &Projects) -> Vec<(ProjectType, PathBuf)> {
    let mut games = detect_games();
    for descriptor in &projects.list {
        let folder = Path::new(&descriptor.data_path);
        if !games.iter().any(|(game, _)| *game == descriptor.project_type) && folder.is_dir() {
            games.push((descriptor.project_type, folder.to_owned()));
        }
    }
    games.retain(|(game, _)| is_supported_game(*game));
    games.sort_by_key(|(game, _)| *game as i32);
    games
}

/// Opens the files of a source, and makes it the one in use. For another project or game that can take a while. The one in use
/// stays as it is, if it is the same.
pub fn open_source(cx: &TaskContext, source: &RetargetSource) -> Result<Arc<RetargetProject>> {
    let sources = cx.read(|project| Ok(project.parts.get::<RetargetSources>().ok().cloned().unwrap_or_default()))?;
    if let Some(project) = sources.project.filter(|project| project.source == *source) {
        return Ok(project);
    }
    let opened = Arc::new(read_source(cx, source)?);
    cx.edit(|project| {
        project.parts.insert(RetargetSources { project: Some(opened.clone()), character: None });
        Ok(())
    })?;
    Ok(opened)
}

fn read_source(cx: &TaskContext, source: &RetargetSource) -> Result<RetargetProject> {
    let shared = cx.shared();
    let (settings, text) = (shared.get::<Settings>(), text(shared));
    let of_model = |model: &ProjectModel| {
        (model.descriptor.project_type, SourceFiles::Project(model.files.clone()), model.aliases.clone())
    };
    let (game, files, aliases) = match source {
        RetargetSource::Current => cx.read(|project| Ok(of_model(project.parts.get()?)))?,
        RetargetSource::Project(guid) => {
            let projects = shared.get::<Projects>();
            let descriptor = projects.descriptor(guid)?;
            check_game(descriptor.project_type)?;
            let open = projects.id_of(guid).map(|id| cx.for_project(id));
            match open.map(|open| open.read(|project| Ok(of_model(project.parts.get()?)))) {
                Some(Ok(opened)) => opened,
                // It isn't open, or not yet
                _ => {
                    prepare_oodle(Path::new(&descriptor.data_path), shared);
                    let (model, warnings) = ProjectModel::open(descriptor, &settings, &text, |step| {
                        cx.message(text(step.key(), &[]));
                        cx.check()
                    })?;
                    warnings.iter().for_each(log_warning);
                    of_model(&model)
                }
            }
        }
        RetargetSource::Game(game) => {
            check_game(*game)?;
            let games = vanilla_games(&shared.get::<Projects>());
            let folder = games.into_iter().find(|(other, _)| other == game).map(|(_, folder)| folder);
            let folder = folder.ok_or_else(|| AppError::not_found(format!("{game} isn't installed")))?;
            prepare_oodle(&folder, shared);
            let options = OpenOptions {
                prefer_loose: settings.project.Project_VFS_Prefer_Loose_Files,
                dictionaries: Assets::path("UXM Dictionaries"),
                text: text.clone(),
            };
            let progress = |done, count| cx.progress(done, count);
            let (files, mut warnings) = open_game(*game, &folder.to_string_lossy(), &options, progress)?;
            let (aliases, more) = Aliases::of_game(*game, &settings.project, &text);
            warnings.extend(more);
            warnings.iter().for_each(log_warning);
            (*game, SourceFiles::Game(files), aliases)
        }
    };
    let listed = files.fs().list(&VfsPath::new("/chr")?)?.into_iter().filter(|file| !file.is_folder);
    let listed = listed.filter(|file| file.name.to_ascii_lowercase().contains(".anibnd"));
    let characters: std::collections::BTreeSet<_> =
        listed.filter_map(|file| crate::names::character_of(&file.name)).collect();
    let characters = characters.into_iter().collect();
    Ok(RetargetProject { source: source.clone(), game, files, aliases, characters })
}

fn check_game(game: ProjectType) -> Result<()> {
    if is_supported_game(game) {
        return Ok(());
    }
    Err(AppError::unsupported(format!("The animations of {game} can't be read")))
}

/// Opens a character of the source in use, and makes it the one in use.
pub fn open_character(cx: &TaskContext, name: &str) -> Result<Arc<RetargetCharacter>> {
    let sources = cx.read(|project| Ok(project.parts.get::<RetargetSources>().ok().cloned().unwrap_or_default()))?;
    let project = sources.project.ok_or_else(|| AppError::not_found("No source is open"))?;
    // The files of this project can have been saved since
    let is_current = project.source == RetargetSource::Current;
    let is_same = |open: &Arc<RetargetCharacter>| open.character.name.eq_ignore_ascii_case(name);
    if let Some(open) = sources.character.filter(|open| !is_current && is_same(open)) {
        return Ok(open);
    }
    let words = cx.shared().get::<Localization>();
    let format = GameFormat::new(project.game, &cx.shared().get::<Settings>(), words.clone())?;
    let character = AnimationCharacter::read(project.files.fs(), &format, name, ModelKind::Character, None)?;
    let missing = || AppError::unsupported(words.format("ANIM_Open_No_Animations", &[&name]));
    let character = character.ok_or_else(missing)?;
    let clips = character.clips_alone();
    if clips.is_empty() {
        return Err(missing());
    }
    let opened = Arc::new(RetargetCharacter { project: project.clone(), character, clips });
    cx.edit(|this| {
        let sources = this.parts.get_mut::<RetargetSources>()?;
        // Another source can have been opened meanwhile
        if sources.project.as_ref().is_some_and(|open| Arc::ptr_eq(open, &project)) {
            sources.character = Some(opened.clone());
        }
        Ok(())
    })?;
    Ok(opened)
}
