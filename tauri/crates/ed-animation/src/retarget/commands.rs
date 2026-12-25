use sb_contract::{ProjectType, Registry, Result, TaskContext};
use sb_core::app_host::Projects;
use sb_project::project_model::ProjectModel;
use sb_resources::animation_data::is_supported_game;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{open_character, open_source, vanilla_games, Preset, PresetOf, RetargetSource};
use crate::bank::opened;
use crate::names::{animation_id, animation_name};

pub fn register(r: &mut Registry) {
    r.task("animation/retarget/sources", |cx, (): ()| sources(&cx));
    r.task("animation/retarget/open", |cx, args: SourceArgs| open(&cx, args));
    r.task("animation/retarget/character", |cx, args: CharacterArgs| character(&cx, &args.name));
    super::run::register(r);
    r.task("animation/retarget/preset", |cx, args: OfPreset| {
        let (files, path) = place(&cx, &args)?;
        Ok(Preset::read(&files, &cx.shared().get::<Localization>(), &path))
    });
    r.task("animation/retarget/preset/save", |cx, args: SavePreset| {
        let (files, path) = place(&cx, &args.of)?;
        args.preset.write(&files, &cx.shared().get::<Localization>(), &path)
    });
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "RetargetSource")]
pub enum SourceArgs {
    /// The project itself, as its files are.
    Current,
    Project {
        guid: String,
    },
    /// A game as it was installed.
    Game {
        game: ProjectType,
    },
}

/// Where clips can be taken from, beside the project itself.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "RetargetSources")]
pub struct SourceList {
    pub projects: Vec<SourceProject>,
    pub games: Vec<SourceGame>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "RetargetSourceGame")]
pub struct SourceGame {
    pub game: ProjectType,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "RetargetSourceProject")]
pub struct SourceProject {
    pub guid: String,
    pub name: String,
    /// Its short name, such as `DS3`.
    pub game: String,
}

/// The characters of an open source.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "RetargetCharacters")]
#[serde(rename_all = "camelCase")]
pub struct CharacterList {
    pub game: ProjectType,
    /// Its short name, such as `DS3`.
    pub game_name: String,
    pub characters: Vec<Named>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "NamedAnimation")]
pub struct Named {
    pub id: String,
    /// The alias, if there is one.
    pub name: Option<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "RetargetCharacterName")]
pub struct CharacterArgs {
    pub name: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "RetargetCharacter")]
pub struct CharacterInfo {
    pub name: String,
    /// The character whose animations it plays.
    pub set: String,
    pub bones: Vec<String>,
    pub clips: Vec<SourceClip>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "RetargetClip")]
#[serde(rename_all = "camelCase")]
pub struct SourceClip {
    pub id: u32,
    pub name: String,
    pub alias: Option<String>,
    /// The name of the same animation in this project's game. Null if the game can't have it.
    pub target: Option<String>,
}

/// A pair of skeletons, of which the target is the open character's.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "OfRetargetPreset")]
#[serde(tag = "kind")]
pub enum OfPreset {
    Character {
        game: ProjectType,
        set: String,
    },
    /// The skeleton of an imported file.
    File {
        joints: Vec<String>,
    },
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SaveRetargetPreset")]
pub struct SavePreset {
    pub of: OfPreset,
    pub preset: Preset,
}

fn sources(cx: &TaskContext) -> Result<SourceList> {
    let own = cx.read(|project| Ok(project.parts.get::<ProjectModel>()?.descriptor.project_guid.clone()))?;
    let projects = cx.shared().get::<Projects>();
    let others =
        projects.list.iter().filter(|other| other.project_guid != own && is_supported_game(other.project_type));
    let words = cx.shared().get::<Localization>();
    let named = |game: ProjectType| SourceGame {
        game,
        name: words.get(&format!("PROJECT_Enum_ProjectType_{game}")).to_owned(),
    };
    Ok(SourceList {
        projects: others
            .map(|other| SourceProject {
                guid: other.project_guid.clone(),
                name: other.project_name.clone(),
                game: other.project_type.to_string(),
            })
            .collect(),
        games: vanilla_games(&projects).into_iter().map(|(game, _)| named(game)).collect(),
    })
}

fn open(cx: &TaskContext, args: SourceArgs) -> Result<CharacterList> {
    let source = match args {
        SourceArgs::Current => RetargetSource::Current,
        SourceArgs::Project { guid } => RetargetSource::Project(guid),
        SourceArgs::Game { game } => RetargetSource::Game(game),
    };
    let project = open_source(cx, &source)?;
    let named = |id: &String| Named { id: id.clone(), name: project.character_name(id).map(str::to_owned) };
    Ok(CharacterList {
        game: project.game,
        game_name: project.game.to_string(),
        characters: project.characters.iter().map(named).collect(),
    })
}

fn character(cx: &TaskContext, name: &str) -> Result<CharacterInfo> {
    let target = cx.read(|project| Ok(project.parts.get::<ProjectModel>()?.descriptor.project_type))?;
    let opened = open_character(cx, name)?;
    let character = &opened.character;
    let clips = opened.clips.iter().map(|clip| SourceClip {
        id: clip.id,
        name: clip.name.clone(),
        alias: opened.project.clip_name(&character.name, &clip.name).map(str::to_owned),
        target: animation_id(target, &clip.name).map(|id| animation_name(target, id)),
    });
    Ok(CharacterInfo {
        name: character.name.clone(),
        set: character.set.clone(),
        bones: character.skeleton().bones.iter().map(|bone| bone.name.clone()).collect(),
        clips: clips.collect(),
    })
}

fn place(cx: &TaskContext, of: &OfPreset) -> Result<(sb_project::vfs::ProjectFiles, sb_project::vfs::VfsPath)> {
    cx.read(|project| {
        let target = &opened(project)?.character.set;
        let path = match of {
            OfPreset::Character { game, set } => PresetOf::Character { game: *game, set }.path(target)?,
            OfPreset::File { joints } => PresetOf::File { key: &super::file_skeleton_key(joints) }.path(target)?,
        };
        Ok((project.parts.get::<ProjectModel>()?.files.clone(), path))
    })
}
