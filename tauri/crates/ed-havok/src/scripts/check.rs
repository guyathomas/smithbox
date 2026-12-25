//! Runs the top level of a script as the game does when it loads it, to see whether it still loads (`HavokScriptCheck.cs`): no wrong
//! syntax, no error while it defines its functions, tables and names, no function that something else takes the place of, and no `env`
//! or `act` with a name that isn't defined. The functions of the engine are stood in for.
//!
//! The insides of functions only run in the game, so a mistake in one doesn't show here. The scripts end with a metatable for `_G` that
//! makes a function of every name that isn't defined; the games call a few of those, and they are no errors.
//!
//! Havok Script is a kind of Lua 5.1. This is Lua 5.2 with the names of 5.1 that scripts use, as in C#.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use fancy_regex::Regex;
use mlua::{Error, HookTriggers, Lua, LuaOptions, MultiValue, StdLib, Table, Value, VmState};
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

use super::script_text::regex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub enum ScriptSeverity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ScriptProblem {
    pub severity: ScriptSeverity,
    /// From 1. Null when it isn't known.
    pub line: Option<usize>,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
pub struct ScriptCheck {
    pub problems: Vec<ScriptProblem>,
    /// How many functions the script defines.
    pub functions: usize,
    /// How many names it gives to `env` and `act`.
    pub names: usize,
    pub seconds: f64,
}

/// What stands in for the engine. Those that the scripts of the games call are all here. The types of Havok are objects whose methods
/// do nothing and give another one.
///
/// What catches errors doesn't catch the one that ends an endless loop.
const ENGINE: &str = r#"
    local is_stopped = ...
    local function through(...)
        if is_stopped() then error("endless") end
        return ...
    end
    local protected, handled, resumed = pcall, xpcall, coroutine.resume
    pcall = function (...) return through(protected(...)) end
    xpcall = function (...) return through(handled(...)) end
    coroutine.resume = function (...) return through(resumed(...)) end
    math.mod = math.fmod
    unpack = table.unpack
    table.getn = function (t) return #t end
    collectgarbage = function () return 0 end
    print = function () end
    local function number() return 0 end
    local function nothing() return nil end
    local function no() return false end
    env, hkbGetVariable = number, number
    act, hkbFireEvent, hkbSetVariable, hkbSetBoneLocalSpace, hkbSetBoneModelSpace = nothing, nothing, nothing, nothing, nothing
    hkbIsNodeActive, hkbIsBoneValid = no, no
    hkbGetHandleEventName = function () return "" end
    local function object()
        return setmetatable({}, { __index = function () return function () return object() end end })
    end
    local function type() return { new = function () return object() end } end
    hkVector4, hkQuaternion, hkQsTransform = type(), type(), type()
    hkbGetBoneLocalSpace, hkbGetBoneModelSpace, hkbGetOldBoneModelSpace, hkbGetWorldFromModel = object, object, object, object
"#;

/// The functions that scripts can't have here: they read files, take bytecode, or do something to this program.
const REMOVED: [&str; 4] = ["dofile", "loadfile", "load", "require"];

/// The functions of `os` that are harmless.
const OF_OS: [&str; 4] = ["time", "clock", "date", "difftime"];

/// A top level that loops is stopped after so many steps of so many instructions. That of the player of Elden Ring takes less than a
/// million.
const STEP: u32 = 100_000;
const STEPS: u32 = 2_000;

/// More memory than this is an endless loop, too.
const MEMORY: usize = 1 << 30;

/// So many of the names that the game has to define are listed.
const NAMES: usize = 12;

/// A script that a character has with another one, by its file name.
pub struct Companion {
    pub name: String,
    pub text: String,
}

/// Checks a script. `companions` are the other scripts of the character, which the game loads with it.
pub fn check(words: &Localization, name: &str, text: &str, companions: &[Companion]) -> ScriptCheck {
    let start = Instant::now();
    let mut check = Checker { words, result: ScriptCheck::default() };
    if let Err(error) = check.run(name, text, companions) {
        check.add(ScriptSeverity::Error, None, "HAVOK_Script_Check_Internal", &[&error.to_string()]);
    }
    ScriptCheck { seconds: Duration::as_secs_f64(&start.elapsed()), ..check.result }
}

struct Checker<'a> {
    words: &'a Localization,
    result: ScriptCheck,
}

/// What the top level did.
struct Attempt {
    lua: Lua,
    /// The type of the first value of each global that the script defines.
    first: HashMap<String, &'static str>,
    /// The names that were read before they were defined.
    undefined: BTreeSet<String>,
    failure: Option<Failure>,
    /// Scripts with wrong syntax.
    broken: Vec<String>,
}

enum Failure {
    Syntax { line: Option<usize>, message: String },
    Runtime { line: Option<usize>, message: String },
    Endless,
}

impl Checker<'_> {
    fn add(&mut self, severity: ScriptSeverity, line: Option<usize>, key: &str, arguments: &[&str]) {
        let arguments: Vec<_> =
            arguments.iter().map(|argument| argument as &dyn sb_settings::localization::Argument).collect();
        self.result.problems.push(ScriptProblem { severity, line, message: self.words.format(key, &arguments) });
    }

    fn run(&mut self, name: &str, text: &str, companions: &[Companion]) -> mlua::Result<()> {
        use ScriptSeverity::{Error, Warning};
        let mut attempt = attempt(name, text, companions, false)?;
        // The game defines some names, such as those of the states that Dark Souls Nightreign's network test uses as keys of tables
        if matches!(attempt.failure, Some(Failure::Runtime { .. })) && !attempt.undefined.is_empty() {
            let again = self::attempt(name, text, companions, true)?;
            if again.failure.is_none() {
                let mut names: Vec<_> = again.undefined.iter().take(NAMES).map(String::as_str).collect();
                if again.undefined.len() > NAMES {
                    names.push("…");
                }
                self.add(Warning, None, "HAVOK_Script_Check_Game_Names", &[&names.join(", ")]);
                attempt = again;
            }
        }
        if !attempt.broken.is_empty() {
            self.add(Warning, None, "HAVOK_Script_Check_Companion_Failed", &[&attempt.broken.join(", ")]);
        }
        match &attempt.failure {
            Some(Failure::Syntax { line, message }) => {
                self.add(Error, *line, "HAVOK_Script_Check_Syntax", &[message]);
            }
            Some(Failure::Runtime { line, message }) => {
                self.add(Error, *line, "HAVOK_Script_Check_Runtime", &[message]);
            }
            Some(Failure::Endless) => self.add(Error, None, "HAVOK_Script_Check_Endless", &[]),
            None => self.inspect(text, &attempt)?,
        }
        Ok(())
    }

    /// Looks at the globals that are there after the top level ran.
    fn inspect(&mut self, text: &str, attempt: &Attempt) -> mlua::Result<()> {
        // A name for a function that the decompiler made up
        static MADE_UP: LazyLock<Regex> = LazyLock::new(|| regex(r"^f\d+_local\d+$"));
        static ID: LazyLock<Regex> = LazyLock::new(|| regex(r"(?<![\w\.:])(env|act)\(\s*([A-Za-z_]\w*)\s*[,)]"));
        let globals = attempt.lua.globals();
        let type_of = |name: &str| globals.raw_get::<Value>(name).map(|value| type_name(&value));
        let mut first: Vec<_> = attempt.first.iter().collect();
        first.sort_unstable();
        for (name, ty) in first {
            if MADE_UP.is_match(name).unwrap_or(false) {
                continue;
            }
            match type_of(name)? {
                "function" => self.result.functions += 1,
                // Whatever calls it fails
                now if *ty == "function" => {
                    let line = last_assignment(text, name);
                    self.add(ScriptSeverity::Error, line, "HAVOK_Script_Check_Overwritten", &[name, now]);
                }
                _ => {}
            }
        }

        // What an argument or a local variable holds can't be known
        let locals = locals(text);
        let (mut named, mut reported) = (HashSet::new(), HashSet::new());
        for (at, line) in text.split('\n').enumerate() {
            for found in ID.captures_iter(line).flatten() {
                let (call, id) = (&found[1], &found[2]);
                if locals.contains(id) {
                    continue;
                }
                let ty = type_of(id)?;
                if ty == "number" {
                    named.insert(id.to_owned());
                } else if reported.insert(id.to_owned()) {
                    let line = Some(at + 1);
                    match ty {
                        "nil" => self.add(ScriptSeverity::Error, line, "HAVOK_Script_Check_Undefined_ID", &[call, id]),
                        ty => {
                            self.add(ScriptSeverity::Error, line, "HAVOK_Script_Check_Not_Number_ID", &[call, id, ty])
                        }
                    }
                }
            }
        }
        self.result.names = named.len();
        Ok(())
    }
}

fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Integer(_) => "number",
        value => value.type_name(),
    }
}

/// Runs the top level once. With `provide` every name that isn't defined is a number, else it is nil.
fn attempt(name: &str, text: &str, companions: &[Companion], provide: bool) -> mlua::Result<Attempt> {
    let libraries = StdLib::TABLE | StdLib::STRING | StdLib::MATH | StdLib::COROUTINE | StdLib::BIT | StdLib::OS;
    let lua = Lua::new_with(libraries, LuaOptions::default())?;
    let globals = lua.globals();
    for name in REMOVED {
        globals.raw_set(name, Value::Nil)?;
    }
    let (os, harmless): (Table, _) = (globals.raw_get("os")?, lua.create_table()?);
    for name in OF_OS {
        harmless.raw_set(name, os.raw_get::<Value>(name)?)?;
    }
    globals.raw_set("os", harmless)?;
    globals.raw_get::<Table>("string")?.raw_set("dump", Value::Nil)?;
    let is_stopped = Rc::new(Cell::new(false));
    let stopped = is_stopped.clone();
    lua.load(ENGINE).set_name("=engine").call::<()>(lua.create_function(move |_, ()| Ok(stopped.get()))?)?;
    lua.set_memory_limit(MEMORY)?;

    let first = Rc::new(RefCell::new(HashMap::new()));
    let undefined = Rc::new(RefCell::new(BTreeSet::new()));
    let meta = lua.create_table()?;
    let define = {
        let first = first.clone();
        lua.create_function(move |_, (table, key, value): (Table, Value, Value)| {
            if let Value::String(name) = &key {
                first.borrow_mut().entry(name.to_string_lossy()).or_insert(type_name(&value));
            }
            table.raw_set(key, value)
        })?
    };
    let read = {
        let undefined = undefined.clone();
        // Each has another number, so that they are different keys of a table
        let next = Cell::new(-1_000_000);
        lua.create_function(move |_, (table, key): (Table, Value)| {
            let Value::String(name) = &key else { return Ok(Value::Nil) };
            undefined.borrow_mut().insert(name.to_string_lossy());
            if !provide {
                return Ok(Value::Nil);
            }
            let number = Value::Number(f64::from(next.replace(next.get() - 1)));
            table.raw_set(key, number.clone())?;
            Ok(number)
        })?
    };
    meta.raw_set("__newindex", define)?;
    meta.raw_set("__index", read)?;

    // Those of the character first, as they have names that this one needs. What is wrong with them is told when they are checked
    let mut broken = Vec::new();
    for companion in companions {
        globals.set_metatable(Some(meta.clone()))?;
        if let Err(Failure::Syntax { .. }) = run(&lua, &is_stopped, &companion.name, &companion.text) {
            broken.push(companion.name.clone());
        }
    }
    // Every script ends with a metatable of its own
    globals.set_metatable(Some(meta))?;
    first.borrow_mut().clear();
    undefined.borrow_mut().clear();
    let failure = run(&lua, &is_stopped, name, text).err();
    let (first, undefined) = (first.take(), undefined.take());
    Ok(Attempt { lua, first, undefined, failure, broken })
}

fn run(lua: &Lua, is_stopped: &Rc<Cell<bool>>, name: &str, text: &str) -> Result<(), Failure> {
    let failed = |error: Error| {
        let (line, message) = explain(&error);
        match error {
            Error::SyntaxError { .. } => Failure::Syntax { line, message },
            _ => Failure::Runtime { line, message },
        }
    };
    // Without a mode it would also take bytecode
    let chunk = lua.load(text).set_name(format!("={name}")).set_mode(mlua::chunk::ChunkMode::Text);
    let chunk = chunk.into_function().map_err(failed)?;
    is_stopped.set(false);
    let (steps, stopped) = (Cell::new(0), is_stopped.clone());
    let hook = lua.set_hook(HookTriggers::new().every_nth_instruction(STEP), move |_, _| {
        steps.set(steps.get() + 1);
        if steps.get() <= STEPS {
            return Ok(VmState::Continue);
        }
        stopped.set(true);
        Err(Error::runtime("endless"))
    });
    hook.map_err(failed)?;
    let result = chunk.call::<MultiValue>(());
    lua.remove_hook();
    match result {
        _ if is_stopped.get() => Err(Failure::Endless),
        Err(error) if is_out_of_memory(&error) => Err(Failure::Endless),
        Err(error) => Err(failed(error)),
        Ok(_) => Ok(()),
    }
}

fn is_out_of_memory(error: &Error) -> bool {
    match error {
        Error::MemoryError(_) => true,
        Error::CallbackError { cause, .. } => is_out_of_memory(cause),
        _ => false,
    }
}

/// `c0000.hks:12: '=' expected near 'x'` as the line and the rest, without the list of the calls behind it.
fn explain(error: &Error) -> (Option<usize>, String) {
    static PLACE: LazyLock<Regex> = LazyLock::new(|| regex(r"^[^\n]*?:(\d+): "));
    let message = match error {
        Error::SyntaxError { message, .. } | Error::RuntimeError(message) => message.clone(),
        Error::CallbackError { cause, .. } => cause.to_string(),
        error => error.to_string(),
    };
    let message = message.split("\nstack traceback:").next().unwrap_or_default();
    match PLACE.captures(message) {
        Ok(Some(found)) => (found[1].parse().ok(), message[found[0].len()..].to_owned()),
        _ => (None, message.to_owned()),
    }
}

/// Every name that is a local variable or an argument somewhere.
fn locals(text: &str) -> HashSet<&str> {
    static PLACES: LazyLock<[Regex; 3]> = LazyLock::new(|| {
        [
            regex(r"\blocal\s+(?:function\s+)?([A-Za-z_][\w\s,]*)"),
            regex(r"\bfunction\b[^(\n]*\(([^)]*)\)"),
            regex(r"\bfor\s+([A-Za-z_][\w\s,]*?)\s*(?:=|\bin\b)"),
        ]
    });
    let found = PLACES.iter().flat_map(|place| place.captures_iter(text).flatten()).filter_map(|found| found.get(1));
    let names = found.flat_map(|found| found.as_str().split(','));
    names.filter_map(|name| name.split_whitespace().next()).collect()
}

/// The last line (from 1) that begins with an assignment to a name.
fn last_assignment(text: &str, name: &str) -> Option<usize> {
    let is_assignment = |line: &str| {
        let value = line.trim_start().strip_prefix(name).and_then(|rest| rest.trim_start().strip_prefix('='));
        value.is_some_and(|value| !value.is_empty() && !value.starts_with('='))
    };
    let lines: Vec<_> = text.split('\n').collect();
    lines.iter().rposition(|line| is_assignment(line)).map(|at| at + 1)
}
