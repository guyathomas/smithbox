//! Names for the numbers that a script passes to `env` and `act` (`HavokScriptAnnotations.cs`), as the community writes them:
//! `env(GetSpEffectID, 100)` for `env(1116, 100)`, with the names defined at the top of the script, so that it still runs. They come
//! from `Assets/HAVOK/Script Annotations`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, LazyLock};

use indexmap::IndexMap;
use parking_lot::Mutex;
use sb_contract::ProjectType;
use sb_lua::lua_lang::{tokenize, LuaSource, LuaToken, LuaTokenKind};
use sb_settings::Assets;
use serde::Deserialize;

/// A number, and what is known of it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Annotation {
    pub id: i32,
    pub name: Option<String>,
    /// The community's note.
    pub comment: Option<String>,
    /// What the game reads after the number.
    pub takes: Option<String>,
    /// What `env` gives back.
    pub returns: Option<String>,
    /// `false` when the game ignores it.
    pub handled: Option<bool>,
    /// The Japanese name that the game has for it, and takes in place of the number.
    pub official: Option<String>,
}

/// Which of the two functions a number is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Call {
    Env,
    Act,
}

impl Call {
    fn of(name: &str) -> Option<Self> {
        match name {
            "env" => Some(Self::Env),
            "act" => Some(Self::Act),
            _ => None,
        }
    }

    /// Keeps a name apart from one that the script has for something else.
    fn suffix(self) -> &'static str {
        match self {
            Self::Env => "_Env",
            Self::Act => "_Act",
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct File {
    source: Option<String>,
    env: Vec<Annotation>,
    act: Vec<Annotation>,
}

type Entries = IndexMap<i32, Annotation>;

#[derive(Debug)]
pub struct Annotations {
    game: ProjectType,
    source: Option<String>,
    env: Entries,
    act: Entries,
}

/// Names at the top of a script, by their numbers.
type Defined = BTreeMap<i32, String>;

/// A token that another text takes the place of.
struct Replaced {
    start: usize,
    length: usize,
    name: String,
}

impl Annotations {
    /// Those of a game. `None` when it has none. Each file is read once.
    pub fn of(game: ProjectType) -> Option<Arc<Self>> {
        static READ: LazyLock<Mutex<HashMap<ProjectType, Option<Arc<Annotations>>>>> = LazyLock::new(Mutex::default);
        READ.lock().entry(game).or_insert_with(|| Self::read(game).map(Arc::new)).clone()
    }

    fn read(game: ProjectType) -> Option<Self> {
        let path = Assets::path("HAVOK/Script Annotations").join(format!("{game:?}.json"));
        if !path.exists() {
            return None;
        }
        let file = std::fs::read(&path).map_err(|error| error.to_string());
        let file = file.and_then(|data| serde_json::from_slice(&data).map_err(|error| error.to_string()));
        let File { source, env, act } =
            file.inspect_err(|error| tracing::error!("{} can't be read: {error}", path.display())).ok()?;
        let by_id = |entries: Vec<Annotation>| {
            let mut found = Entries::new();
            for entry in entries {
                found.entry(entry.id).or_insert(entry);
            }
            found
        };
        Some(Self { game, source, env: by_id(env), act: by_id(act) })
    }

    pub fn entries(&self, call: Call) -> impl Iterator<Item = &Annotation> {
        self.table(call).values()
    }

    fn table(&self, call: Call) -> &Entries {
        match call {
            Call::Env => &self.env,
            Call::Act => &self.act,
        }
    }

    /// The script with every number in `env(…)` and `act(…)` named, and all names of the game defined at the top. `None` when it
    /// has no such call.
    pub fn apply(&self, text: &str) -> Option<String> {
        let source = LuaSource::new(text);
        let tokens = tokenize(&source, None, false);
        // One of these is never given to a number: c0000.hks has a function SetTurnSpeed that calls act(2004, …), and the
        // community calls that number SetTurnSpeed, too
        let taken = names(&source, &tokens);
        let mut used = [Defined::new(), Defined::new()];
        let mut replaced = Vec::new();
        for (call, argument) in calls(&source, &tokens, LuaTokenKind::Number) {
            let Ok(id) = source.text(argument).parse::<i32>() else { continue };
            let name = used[call as usize].entry(id).or_insert_with(|| self.name_of(call, id, &taken));
            replaced.push(Replaced { start: argument.start, length: argument.length, name: name.clone() });
        }
        if replaced.is_empty() {
            return None;
        }
        // Also those that aren't used, to write new calls with
        for call in [Call::Env, Call::Act] {
            for id in self.table(call).keys() {
                used[call as usize].entry(*id).or_insert_with(|| self.name_of(call, *id, &taken));
            }
        }
        Some(self.header(&used) + &replace(&source, replaced))
    }

    fn name_of(&self, call: Call, id: i32, taken: &HashSet<&str>) -> String {
        let known = self.table(call).get(&id).and_then(|entry| entry.name.clone());
        let name = known.unwrap_or_else(|| format!("Unknown{id}"));
        apart(name, call, taken)
    }

    /// The calls with a string that is the Japanese name of a number whose other name is known.
    fn official_calls<'a>(&'a self, source: &LuaSource, tokens: &[LuaToken]) -> Vec<(LuaToken, &'a Annotation, Call)> {
        let by_official = |call| {
            let mut found = HashMap::new();
            for entry in self.entries(call).filter(|entry| entry.name.is_some()) {
                if let Some(official) = entry.official.as_deref().filter(|official| !official.is_empty()) {
                    found.entry(official).or_insert(entry);
                }
            }
            found
        };
        let known = [by_official(Call::Env), by_official(Call::Act)];
        let found = calls(source, tokens, LuaTokenKind::String).into_iter().filter_map(|(call, argument)| {
            let name = plain_string(source.text(argument))?;
            Some((*argument, *known[call as usize].get(name)?, call))
        });
        found.collect()
    }

    pub fn count_official_names(&self, text: &str) -> usize {
        let source = LuaSource::new(text);
        let tokens = tokenize(&source, None, false);
        self.official_calls(&source, &tokens).len()
    }

    /// The script with names in place of the Japanese strings, and their number: `env("特殊効果IDを取得", 100)` becomes
    /// `env(HasSpEffect, 100)`. The names that it doesn't define yet are defined at the top. `None` when there are none.
    pub fn replace_official_names(&self, text: &str) -> Option<(String, usize)> {
        let source = LuaSource::new(text);
        let tokens = tokenize(&source, None, false);
        let calls = self.official_calls(&source, &tokens);
        if calls.is_empty() {
            return None;
        }
        let taken = names(&source, &tokens);
        let mut defined: HashMap<&str, i32> = HashMap::new();
        for [name, equals, value] in tokens.array_windows() {
            let is_definition = name.kind == LuaTokenKind::Name && name.column == 1 && equals.is("=");
            if is_definition && value.kind == LuaTokenKind::Number {
                if let Ok(id) = source.text(value).parse() {
                    defined.entry(source.text(name)).or_insert(id);
                }
            }
        }
        let mut new = [Defined::new(), Defined::new()];
        let mut chosen: HashMap<(Call, i32), String> = HashMap::new();
        let mut replaced = Vec::new();
        for (argument, entry, call) in &calls {
            let name = chosen.entry((*call, entry.id)).or_insert_with(|| {
                let is_defined = |name: &str| defined.get(name) == Some(&entry.id);
                let mut name = entry.name.clone().unwrap_or_default();
                if !is_defined(&name) {
                    name = apart(name, *call, &taken);
                    if !is_defined(&name) {
                        new[*call as usize].insert(entry.id, name.clone());
                    }
                }
                name
            });
            replaced.push(Replaced { start: argument.start, length: argument.length, name: name.clone() });
        }
        let body = replace(&source, replaced);
        let text = if new.iter().all(Defined::is_empty) { body } else { self.header(&new) + &body };
        Some((text, calls.len()))
    }

    /// The definitions of names, laid out as in the scripts of the community: a gap after each hundred.
    fn header(&self, used: &[Defined; 2]) -> String {
        let source = self.source.as_deref().unwrap_or("Smithbox");
        let line = "------------------------------------------\n";
        let mut header = format!(
            "{line}-- Annotated by Smithbox: env/act IDs named from {source}\n-- Unknown<id>: an ID with no known name\n{line}\n"
        );
        self.section(&mut header, "Conditions", "env( <condition>, <args> )", Call::Env, &used[0]);
        self.section(&mut header, "Commands", "act( <command>, <args> )", Call::Act, &used[1]);
        header
    }

    fn section(&self, header: &mut String, title: &str, usage: &str, call: Call, used: &Defined) {
        if used.is_empty() {
            return;
        }
        let line = "------------------------\n";
        *header += &format!("{line}-- {title}\n-- {usage}\n{line}");
        let mut group = None;
        // The list of the community has Unknown9999 twice
        let mut defined = HashSet::new();
        for (id, name) in used.iter().filter(|(_, name)| defined.insert(*name)) {
            if group.is_some_and(|group| group != id / 100) {
                header.push('\n');
            }
            group = Some(id / 100);
            *header += &format!("{name} = {id}");
            let comment = self.table(call).get(id).map(|entry| self.comment(entry, call)).unwrap_or_default();
            if !comment.is_empty() {
                *header += &format!(" -- {comment}");
            }
            header.push('\n');
        }
        header.push('\n');
    }

    /// `args: <id> | takes: int = -1 | returns: true/false`, or `not handled in ER: always 0`
    fn comment(&self, entry: &Annotation, call: Call) -> String {
        let filled = |text: &Option<String>| text.clone().filter(|text| !text.is_empty());
        let mut parts: Vec<String> = filled(&entry.comment).into_iter().collect();
        parts.extend(filled(&entry.official).map(|official| format!("official: {official}")));
        if entry.handled == Some(false) {
            let does = if call == Call::Env { "always 0" } else { "does nothing" };
            parts.push(format!("not handled in {:?}: {does}", self.game));
        } else {
            parts.extend(entry.takes.as_ref().map(|takes| format!("takes: {takes}")));
            let returns = entry.returns.as_ref().filter(|_| call == Call::Env);
            parts.extend(returns.map(|returns| format!("returns: {returns}")));
        }
        parts.join(" | ")
    }
}

/// Another name when the script has this one for something else, so that it means what it did.
fn apart(name: String, call: Call, taken: &HashSet<&str>) -> String {
    if taken.contains(name.as_str()) {
        name + call.suffix()
    } else {
        name
    }
}

fn names<'a>(source: &'a LuaSource, tokens: &[LuaToken]) -> HashSet<&'a str> {
    let names = tokens.iter().filter(|token| token.kind == LuaTokenKind::Name);
    names.map(|token| source.text(token)).collect()
}

/// The first arguments of `env(…)` and `act(…)` that are single tokens of a kind. Methods and fields with these names are others.
fn calls<'a>(source: &LuaSource, tokens: &'a [LuaToken], kind: LuaTokenKind) -> Vec<(Call, &'a LuaToken)> {
    let mut found = Vec::new();
    for (at, [name, open, argument, after]) in tokens.array_windows().enumerate() {
        let is_call = name.kind == LuaTokenKind::Name && open.is("(") && argument.kind == kind;
        if !is_call || !(after.is(",") || after.is(")")) {
            continue;
        }
        if at > 0 && (tokens[at - 1].is(".") || tokens[at - 1].is(":")) {
            continue;
        }
        found.extend(Call::of(source.text(name)).map(|call| (call, argument)));
    }
    found
}

/// What is in the quotes. `None` for a long string and for one with an escape.
fn plain_string(text: &str) -> Option<&str> {
    let quote = text.chars().next().filter(|quote| matches!(quote, '"' | '\''))?;
    text.strip_prefix(quote)?.strip_suffix(quote).filter(|text| !text.contains('\\'))
}

fn replace(source: &LuaSource, replaced: Vec<Replaced>) -> String {
    let mut text = String::with_capacity(source.as_str().len() + replaced.len() * 16);
    let mut at = 0;
    for Replaced { start, length, name } in replaced {
        text += source.slice(at, start - at);
        text += &name;
        at = start + length;
    }
    text + source.slice(at, source.len() - at)
}
