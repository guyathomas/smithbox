use std::sync::Arc;

use sb_contract::list::ListContent;
use sb_contract::{AppError, DocId, ListRow, ListSource, Project, Registry, Result, TaskContext};
use sb_core::filter::{Candidate, Filter};
use sb_project::project_model::{AliasType, ProjectModel};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::link::{Activity, GameLink, LinkState};
use super::reloader::CharacterReloader;

pub(super) fn register(r: &mut Registry) {
    r.query("game-link/state", state);
    r.task("game-link/reload-world", reload_world);
    r.task("game-link/quit-out", quit_out);
    r.task("game-link/detach", detach);

    r.query("game-link/character-reloader", character_reloader);
    r.list("game-link/characters", Arc::new(CharacterList));
    r.edit("game-link/include-characters", |project, args: IncludeCharacters| {
        let reloader = project.parts.get::<CharacterReloader>()?.clone();
        reloader.include(project, args.characters.as_deref(), args.included)
    });
    r.edit("game-link/watch-characters", |project, watches: bool| {
        let reloader = project.parts.get::<CharacterReloader>()?.clone();
        reloader.set_watching(project, watches)
    });
    r.task("game-link/reload-characters", reload_characters);
}

/// The link to the running game, as the tools show it.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct GameLinkInfo {
    /// Whether this system can reach into a game at all.
    available: bool,
    /// Whether the program knows anything about this game. The rest means nothing without both.
    supported: bool,
    state: LinkState,
    /// The state for the user.
    message: String,
    /// What is being done to the game right now. Nothing else can be until it is over.
    activity: Option<Activity>,
    offers_world_reload: bool,
    /// Whether that saves first. Otherwise the last save is loaded, and what was done since is lost.
    world_reload_saves: bool,
    offers_quit_out: bool,
    /// How the last ones ended.
    last_world_reload: Option<String>,
    last_quit_out: Option<String>,
    version: u32,
    docs: Vec<DocId>,
}

/// Doesn't look for the game: that only happens when a tool wants something from it.
fn state(project: &Project, (): ()) -> Result<GameLinkInfo> {
    let link = project.parts.get::<GameLink>()?;
    let status = link.status();
    let available = link.is_available();
    let message = match status.message {
        _ if !available => link.unavailable(),
        message if message.is_empty() => link.text("GAMELINK_State_Waiting", &[]),
        message => message,
    };
    Ok(GameLinkInfo {
        available,
        supported: link.is_supported(),
        state: status.state,
        message,
        activity: status.activity,
        offers_world_reload: link.offers_world_reload(),
        world_reload_saves: link.world_reload_saves(),
        offers_quit_out: link.offers_quit_out(),
        last_world_reload: status.last_world_reload,
        last_quit_out: status.last_quit_out,
        version: project.version(),
        docs: vec![link.doc()],
    })
}

fn link_of(cx: &TaskContext) -> Result<GameLink> {
    cx.read(|project| project.parts.get::<GameLink>().cloned())
}

/// How it ends is in the state. Only the end of the project stops it halfway, which withdraws what the game was asked for.
fn reload_world(cx: TaskContext, (): ()) -> Result<()> {
    let operation = link_of(&cx)?.begin(Activity::ReloadingWorld)?;
    let _ = operation.reload_world();
    Ok(())
}

/// Like `reload_world`.
fn quit_out(cx: TaskContext, (): ()) -> Result<()> {
    let operation = link_of(&cx)?.begin(Activity::QuittingOut)?;
    let _ = operation.quit_out();
    Ok(())
}

fn detach(cx: TaskContext, (): ()) -> Result<()> {
    link_of(&cx)?.detach();
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct CharacterReloaderInfo {
    /// Whether this game's characters can be reloaded.
    supported: bool,
    /// How many are in the list of those to reload.
    included: u32,
    /// Whether one is reloaded when its files change.
    watches: bool,
    version: u32,
    docs: Vec<DocId>,
}

fn character_reloader(project: &Project, (): ()) -> Result<CharacterReloaderInfo> {
    let reloader = project.parts.get::<CharacterReloader>()?;
    Ok(CharacterReloaderInfo {
        supported: project.parts.get::<GameLink>()?.offers_character_reload(),
        included: reloader.included().len() as u32,
        watches: reloader.is_watching(),
        version: project.version(),
        docs: vec![reloader.doc()],
    })
}

#[derive(Debug, Clone, Deserialize, TS)]
struct IncludeCharacters {
    /// Rows of the list `game-link/characters`. Null: all characters, whatever the list is filtered by.
    characters: Option<Vec<u32>>,
    included: bool,
}

/// Stops at the first one that fails.
fn reload_characters(cx: TaskContext, (): ()) -> Result<()> {
    let (link, names) = cx.read(|project| {
        let names = project.parts.get::<CharacterReloader>()?.included_names();
        Ok((project.parts.get::<GameLink>()?.clone(), names))
    })?;
    if names.is_empty() {
        return Err(AppError::refused(link.text("COMMON_CharacterReloader_Error_No_Characters_Enabled", &[])));
    }
    let operation = link.begin(Activity::ReloadingCharacters)?;
    operation.reload_characters(names.iter().map(String::as_str), || cx.check())
}

/// The characters to choose from. The cells are the name, the alias, and `included` or nothing.
struct CharacterList;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct CharacterListArgs {
    filter: String,
    exact: bool,
}

impl ListSource for CharacterList {
    fn build(&self, project: &Project, args: &serde_json::Value) -> Result<ListContent> {
        let args = CharacterListArgs::deserialize(args)?;
        let filter = Filter::parse(&args.filter, args.exact);
        let aliases = &project.parts.get::<ProjectModel>()?.aliases;
        let reloader = project.parts.get::<CharacterReloader>()?;
        let characters = reloader.characters(project)?;
        let is_match = |id: &u32| {
            characters.get(*id).is_some_and(|character| {
                let alias = aliases.name(AliasType::Characters, &character.name).unwrap_or_default();
                filter.matches(&Candidate::new(&character.name).alias(alias))
            })
        };
        Ok(ListContent { rows: characters.ids().filter(is_match).collect(), docs: vec![reloader.doc()] })
    }

    fn rows(&self, project: &Project, _: &serde_json::Value, ids: &[u32]) -> Result<Vec<ListRow>> {
        let aliases = &project.parts.get::<ProjectModel>()?.aliases;
        let reloader = project.parts.get::<CharacterReloader>()?;
        let characters = reloader.characters(project)?;
        let included = reloader.included();
        let row = |id: &u32| match characters.get(*id) {
            Some(character) => {
                let alias = aliases.name(AliasType::Characters, &character.name).unwrap_or_default();
                let included = if included.contains(id) { "included" } else { "" };
                ListRow::new(*id, vec![character.name.clone(), alias.to_owned(), included.to_owned()])
            }
            None => ListRow::gone(*id),
        };
        Ok(ids.iter().map(row).collect())
    }
}
