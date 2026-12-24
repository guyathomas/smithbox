use std::sync::Arc;

use sb_contract::{DocId, Project, Registry, Result, TaskContext};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::monitor::{LastWrite, MonitorOptions, MonitorStatus};
use super::rows::{self, FlagList};
use super::EventFlags;
use crate::game_link::GameLink;

pub(super) fn register(r: &mut Registry) {
    r.query("event-flags/state", state);
    r.task("event-flags/poll", |cx, (): ()| {
        flags_of(&cx)?.monitor().poll()?;
        cx.read(|project| state(project, ()))
    });
    r.edit("event-flags/options", |project, options: MonitorOptions| {
        project.parts.get::<EventFlags>()?.monitor().set_options(options);
        state(project, ())
    });
    r.edit("event-flags/reset-baseline", |project, (): ()| {
        project.parts.get::<EventFlags>()?.monitor().reset_baseline();
        state(project, ())
    });
    r.edit("event-flags/clear-history", |project, (): ()| {
        project.parts.get::<EventFlags>()?.monitor().clear_history();
        state(project, ())
    });
    r.task("event-flags/detach", |cx, (): ()| {
        flags_of(&cx)?.monitor().detach();
        cx.read(|project| state(project, ()))
    });
    r.task("event-flags/write", |cx, SetFlag { flag, on }: SetFlag| {
        flags_of(&cx)?.monitor().write(flag, on)?;
        cx.read(|project| state(project, ()))
    });
    r.query("event-flags/flag", flag);
    r.query("event-flags/found", rows::found);
    r.list("event-flags/flags", Arc::new(FlagList));
}

fn flags_of(cx: &TaskContext) -> Result<EventFlags> {
    cx.read(|project| project.parts.get::<EventFlags>().cloned())
}

/// The connection to the game's flags. No event says that it changed: every tool that shows it asks the game in turns, with
/// `event-flags/poll`, which answers this.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct EventFlagState {
    /// Whether the program knows where this game has its flags.
    supported: bool,
    /// Why no game can be reached on this system.
    unavailable: Option<String>,
    status: MonitorStatus,
    /// The status for the user. Empty before the game was looked for.
    message: String,
    options: MonitorOptions,
    /// When the flags were read first, in Unix time in milliseconds. Null while none are watched.
    #[ts(type = "number | null")]
    since: Option<i64>,
    /// How many flags the game stores. 0 before that is known.
    stored: u32,
    /// Ranges of flags that aren't shown, because nobody knows their IDs.
    skipped: u32,
    /// Changed bits that belong to no flag.
    unknown: u32,
    last_write: Option<LastWrite>,
    /// Goes up when any of this, a flag or the history changes. Not when only time has passed.
    version: u32,
}

fn state(project: &Project, (): ()) -> Result<EventFlagState> {
    let monitor = project.parts.get::<EventFlags>()?.monitor();
    let info = monitor.info();
    Ok(EventFlagState {
        supported: monitor.is_supported(),
        unavailable: project.parts.get::<GameLink>()?.unavailable(),
        status: info.status,
        message: info.message,
        options: info.options,
        since: info.since,
        stored: info.stored,
        skipped: info.skipped,
        unknown: info.unknown,
        last_write: info.last_write,
        version: info.version,
    })
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct SetFlag {
    #[ts(type = "number")]
    flag: i64,
    on: bool,
}

/// One flag, for the field to change it and wherever else an editor shows one.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct EventFlagDetails {
    /// In the running game. Null when it isn't watched, or the game doesn't store the flag.
    on: Option<bool>,
    /// By the running game, or else by the lists of the project. Null when neither knows.
    stored: Option<bool>,
    /// Its range and what that is for. Null without the lists, which only Elden Ring has.
    summary: Option<String>,
    tooltip: Option<String>,
    version: u32,
    docs: Vec<DocId>,
}

fn flag(project: &Project, flag: FlagArgs) -> Result<EventFlagDetails> {
    let flags = project.parts.get::<EventFlags>()?;
    let (monitor, words, flag) = (flags.monitor(), flags.words(), flag.flag);
    let info = flags.describe(flag);
    let by_lists = || flags.allocation().map(|allocation| allocation.is_stored(flag));
    Ok(EventFlagDetails {
        on: monitor.is_on(flag),
        stored: monitor.is_stored(flag).or_else(by_lists),
        summary: info.as_ref().and_then(|info| info.summary(&words)),
        tooltip: info.map(|info| info.tooltip(&words)),
        version: project.version(),
        docs: vec![flags.doc()],
    })
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct FlagArgs {
    #[ts(type = "number")]
    flag: i64,
}
