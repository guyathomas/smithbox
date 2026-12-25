//! What is shown about a word of a script that the mouse rests on (`HavokHoverDocs.cs`).

use std::sync::LazyLock;

use fancy_regex::Regex;
use sb_contract::{Project, ProjectType, Registry, Result};
use sb_core::script_docs::{ScriptDoc, ScriptDocs, ScriptHover};
use sb_project::project_model::ProjectModel;
use sb_settings::Localization;
use serde::Deserialize;
use ts_rs::TS;

use super::bank::Paired;
use super::script_text::regex;
use super::suggest::{call_key, filled, ENGINE};
use super::{Annotation, Annotations, Call, Script};

pub(super) fn register(r: &mut Registry) {
    r.query("behavior/script/hover", hover);
}

/// A word of a line that the mouse rests on.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
struct HoverBehaviorScript {
    view: u32,
    /// The line up to the word, as it is typed.
    before: String,
    /// With its quotes when it is a string.
    word: String,
    is_string: bool,
}

/// The only one of the functions of the engine that isn't suggested.
const EVENT_NAME: &str = "hkbGetHandleEventName";

/// What is known where the game and its scripts are.
struct Known<'a> {
    words: &'a Localization,
    docs: &'a ScriptDocs,
    names: Option<&'a Annotations>,
}

fn hover(project: &Project, args: HoverBehaviorScript) -> Result<Option<ScriptHover>> {
    let game: ProjectType = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let (words, docs) = (project.shared.get::<Localization>(), ScriptDocs::of("HAVOK/Script Docs", game));
    let names = Annotations::of(game);
    let known = Known { words: &words, docs: &docs, names: names.as_deref() };
    let word = args.word.as_str();
    if args.is_string {
        return Ok(known.official(&args.before, word));
    }
    let before = args.before.trim_end();
    if before.ends_with(['.', ':']) || word.is_empty() {
        return Ok(None);
    }
    if let Some(found) = known.global(word).or_else(|| known.named(&args.before, word)) {
        return Ok(Some(found));
    }
    let paired = Paired::of(project, args.view)?;
    let found = paired.read().find_map(|script| Some((script, script.text().definition_of(word)?)));
    Ok(found.map(|(script, line)| known.function(script, line, word)))
}

/// Which of the two a word is the first argument of.
fn call_before(before: &str) -> Option<Call> {
    static CALL: LazyLock<Regex> = LazyLock::new(|| regex(r"(?<![\w.:])(env|act)\s*\(\s*$"));
    let found = CALL.captures(before).ok().flatten()?;
    Some(if &found[1] == "env" { Call::Env } else { Call::Act })
}

fn param_names(doc: Option<&ScriptDoc>) -> String {
    let params = doc.and_then(|doc| doc.params.as_deref()).unwrap_or_default().iter();
    let name = |name: &str, optional| if optional { format!("[{name}]") } else { name.to_owned() };
    let names: Vec<_> = params.map(|param| name(param.name.as_deref().unwrap_or_default(), param.optional)).collect();
    names.join(", ")
}

fn with_returns(signature: String, returns: Option<&str>) -> String {
    match returns.filter(|returns| !returns.is_empty()) {
        Some(returns) => format!("{signature} → {returns}"),
        None => signature,
    }
}

impl Known<'_> {
    fn doc(&self, of: &str, is_it: impl Fn(&ScriptDoc) -> bool) -> Option<&ScriptDoc> {
        self.docs.entries.iter().find(|doc| doc.of.as_deref() == Some(of) && is_it(doc))
    }

    /// A function of the engine, `env` and `act` too: what the two calls are.
    fn global(&self, name: &str) -> Option<ScriptHover> {
        if name != EVENT_NAME && !ENGINE.contains(&name) {
            return None;
        }
        let doc = self.doc("Global", |doc| doc.name.as_deref() == Some(name))?;
        let signature = with_returns(format!("{name}({})", param_names(Some(doc))), doc.returns.as_deref());
        Some(ScriptHover { signature, ..ScriptHover::default() }.with(Some(doc)))
    }

    /// The name of a number. In the brackets of one of the calls it is one of its own.
    fn named(&self, before: &str, name: &str) -> Option<ScriptHover> {
        let names = self.names?;
        let inside = call_before(before);
        // The script has the name for something else, too
        let bare = name.strip_suffix("_Env").or_else(|| name.strip_suffix("_Act"));
        [Call::Env, Call::Act].into_iter().filter(|call| inside.is_none_or(|inside| inside == *call)).find_map(|call| {
            let find = |name: &str| names.entries(call).find(|entry| entry.name.as_deref() == Some(name));
            find(name).or_else(|| find(bare?)).map(|entry| self.call(entry, call))
        })
    }

    /// `env("アニメ終了か", …)`: the scripts of Dark Souls 3 have many of these.
    fn official(&self, before: &str, string: &str) -> Option<ScriptHover> {
        let call = call_before(before)?;
        let mut letters = string.chars();
        letters.next()?;
        letters.next_back()?;
        let text = letters.as_str();
        let is_it = |entry: &&Annotation| entry.official.as_deref() == Some(text) && filled(&entry.name).is_some();
        self.names?.entries(call).find(is_it).map(|entry| self.call(entry, call))
    }

    fn call(&self, entry: &Annotation, call: Call) -> ScriptHover {
        let (of, function) = if call == Call::Env { ("Env", "env") } else { ("Act", "act") };
        let by_id = self.doc(of, |doc| doc.id == Some(entry.id));
        let doc = by_id.or_else(|| self.doc(of, |doc| doc.id.is_none() && doc.name == entry.name));
        let params = param_names(doc);
        let takes = filled(&entry.takes);
        let arguments = match params.as_str() {
            "" if takes.is_none_or(|takes| takes == "nothing") => String::new(),
            "" => ", …".to_owned(),
            params => format!(", {params}"),
        };
        let returns = entry.returns.as_deref().filter(|_| call == Call::Env);
        let signature = format!("{function}({}{arguments})", entry.name.as_deref().unwrap_or_default());
        let signature = with_returns(signature, doc.and_then(|doc| doc.returns.as_deref()).or(returns));
        let mut notes = vec![self.words.format(call_key(call), &[&entry.id])];
        // The game's reading of the arguments, when they aren't described one by one
        notes.extend(
            takes.filter(|_| params.is_empty()).map(|takes| self.words.format("HAVOK_Completion_Takes", &[&takes])),
        );
        let official = filled(&entry.official);
        notes.extend(official.map(|official| self.words.format("HAVOK_Completion_Official", &[&official])));
        if entry.handled == Some(false) {
            notes.push(self.words.get("HAVOK_Completion_Not_Handled").to_owned());
        }
        let hover = ScriptHover {
            signature,
            description: entry.comment.clone().unwrap_or_default(),
            returns: returns.unwrap_or_default().to_owned(),
            notes,
            ..ScriptHover::default()
        };
        hover.with(doc)
    }

    /// A function of a script, with the comment above it.
    fn function(&self, script: &Script, line: usize, name: &str) -> ScriptHover {
        let text = script.text();
        let above = (0..line).rev().map(|line| text.line(line).trim());
        let mut comment: Vec<_> =
            above.map_while(|line| line.starts_with("--").then(|| line.trim_start_matches('-').trim())).collect();
        comment.reverse();
        let hover = ScriptHover {
            signature: text.line(line).trim().to_owned(),
            description: comment.join("\n"),
            notes: vec![self.words.format("HAVOK_Completion_Function", &[&script.name, &(line + 1)])],
            ..ScriptHover::default()
        };
        hover.with(self.doc("Function", |doc| doc.name.as_deref() == Some(name)))
    }
}
