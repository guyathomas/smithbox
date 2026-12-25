//! Where the scripts of a behavior name its events (`HavokEventView_Scripts.cs`). That none names an event proves nothing: the game
//! fires many itself.

use std::collections::{BTreeSet, HashSet};

use sb_contract::{Project, Registry, Result};
use serde::Serialize;
use ts_rs::TS;

use super::bank::Paired;
use crate::behavior_ui::{event_names, OfBehaviorView};

pub(super) fn register(r: &mut Registry) {
    r.query("behavior/scripts/events", |project, args: OfBehaviorView| events(project, args.view));
}

/// So many lines are listed, and so many names of events that the behavior doesn't have.
const LINES: usize = 60;
const MISSING: usize = 40;

/// What the scripts of a behavior say about its events. It changes with the list of the events, its selection and the scripts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct BehaviorScriptEvents {
    /// The names of all scripts of the behavior.
    scripts: String,
    /// Until then nothing else is known.
    is_read: bool,
    /// Names of events (`W_…`) in the scripts that the behavior doesn't have. The first of them, and the number of all.
    missing: Vec<String>,
    missing_count: usize,
    /// The first lines that name the event that is selected. Null when none is.
    mentions: Option<Vec<BehaviorScriptMention>>,
    has_more: bool,
    /// The names of the scripts with these lines.
    naming: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
struct BehaviorScriptMention {
    path: String,
    name: String,
    /// From 0.
    line: usize,
    function: Option<String>,
    text: String,
}

/// Null for a behavior without scripts.
fn events(project: &Project, view: u32) -> Result<Option<BehaviorScriptEvents>> {
    let paired = Paired::of(project, view)?;
    if paired.is_empty() {
        return Ok(None);
    }
    let mut found = BehaviorScriptEvents { scripts: paired.names(), is_read: paired.is_read(), ..Default::default() };
    if !found.is_read {
        return Ok(Some(found));
    }
    let (names, chosen) = event_names(project, view)?;
    let names: HashSet<&str> = names.iter().map(String::as_str).collect();
    let used = paired.read().flat_map(|script| script.text.literals());
    let missing: BTreeSet<_> = used.filter(|name| name.starts_with("W_") && !names.contains(name)).collect();
    found.missing_count = missing.len();
    found.missing = missing.into_iter().take(MISSING).map(str::to_owned).collect();
    let Some(chosen) = chosen else { return Ok(Some(found)) };
    let mentions = paired.read().flat_map(|script| {
        let mention = |line: &usize| BehaviorScriptMention {
            path: script.path.to_string(),
            name: script.name.clone(),
            line: *line,
            function: script.text.function_at(*line).map(str::to_owned),
            text: script.text.line(*line).trim().to_owned(),
        };
        script.text.lines_of(&chosen).iter().map(mention)
    });
    let mut mentions: Vec<_> = mentions.take(LINES + 1).collect();
    found.has_more = mentions.len() > LINES;
    mentions.truncate(LINES);
    found.mentions = Some(mentions);
    let naming = paired.read().filter(|script| !script.text.lines_of(&chosen).is_empty());
    found.naming = naming.map(|script| script.name.as_str()).collect::<Vec<_>>().join(", ");
    Ok(Some(found))
}

/// Whether a script of the file names an event. The scripts that weren't read don't.
pub(crate) fn is_named<'a>(project: &'a Project, file: u32) -> impl Fn(&str) -> bool + 'a {
    let scripts: Vec<_> = Paired::with(project, file).read().collect();
    move |name| scripts.iter().any(|script| !script.text.lines_of(name).is_empty())
}

/// The scripts of the file that name an event, each with the number of its lines.
pub(crate) fn naming(project: &Project, file: u32, event: &str) -> Vec<(String, usize)> {
    let paired = Paired::with(project, file);
    let count = |script: &super::Script| (script.name.clone(), script.text.lines_of(event).len());
    paired.read().map(count).filter(|(_, lines)| *lines > 0).collect()
}

/// Where a function is defined.
pub(crate) enum FoundFunction {
    /// None go with the file.
    NoScripts,
    /// Not all scripts were read: the names of all.
    Unread(String),
    /// The line is from 1.
    Found { script: String, line: usize },
    /// In none of these.
    Missing(String),
}

/// Looks for a function in the scripts of a file.
pub(crate) fn find_function(project: &Project, file: u32, function: &str) -> FoundFunction {
    let paired = Paired::with(project, file);
    if paired.is_empty() {
        return FoundFunction::NoScripts;
    }
    if !paired.is_read() {
        return FoundFunction::Unread(paired.names());
    }
    let found = paired.read().find_map(|script| Some((script, script.text.definition_of(function)?)));
    match found {
        Some((script, line)) => FoundFunction::Found { script: script.name.clone(), line: line + 1 },
        None => FoundFunction::Missing(paired.names()),
    }
}
