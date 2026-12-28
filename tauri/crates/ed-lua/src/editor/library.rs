//! What the scripts of the shared library (`aicommon`) and of each binder define, and where (`LuaDefinitionIndex.cs`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use indexmap::IndexMap;
use parking_lot::Mutex;
use sb_contract::{AppError, DocId, Project, Registry, Result, TaskContext};
use sb_io::encoding::to_lower_invariant;
use sb_lua::lua_lang::structure::{list_constants, GOAL_LIST_PREFIX};
use sb_lua::lua_lang::{LuaFunction, LuaTokenKind};
use serde::Deserialize;
use ts_rs::TS;

use super::containers::ScriptContent;
use super::loading::read_text;
use super::view::LuaView;
use super::{text, BinderKind, Container, LuaBank, Script};

pub(super) fn register(r: &mut Registry) {
    r.task("lua/names/read", |cx: TaskContext, args: OfScript| read_names(&cx, args.script));
    r.task("lua/definition/go", |cx: TaskContext, args: GoToDefinition| go_to_definition(&cx, &args));
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfLuaScript")]
pub struct OfScript {
    pub script: u32,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "GoToLuaDefinition")]
pub struct GoToDefinition {
    /// Where the name is.
    pub script: u32,
    pub name: String,
}

/// The library as its scripts are now. What of it isn't text yet is left out.
#[derive(Debug, Default)]
pub struct Library {
    /// The binder that it is read from. Empty when the game has none.
    pub name: String,
    /// All its scripts are text.
    pub is_read: bool,
    /// The global functions. Of several with one name the first, and none of a script that the decompiler left something out of.
    pub functions: IndexMap<String, LibraryFunction>,
    /// The global numbers: IDs of goals and enums. Of several with one name the last.
    pub constants: IndexMap<String, f64>,
    /// The first script and line that defines a name. `Goal.Activate` is also found as `Activate`.
    definitions: HashMap<String, (u32, usize)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryFunction {
    pub script: u32,
    pub parameters: Vec<String>,
    pub is_vararg: bool,
}

/// `target, ...`
pub(super) fn parameter_list(parameters: &[String], is_vararg: bool) -> String {
    let more = is_vararg.then_some("...");
    parameters.iter().map(String::as_str).chain(more).collect::<Vec<_>>().join(", ")
}

/// What the scripts of a binder define and call.
#[derive(Debug, Default)]
pub(super) struct Names {
    /// The methods and how often they are called.
    pub methods: IndexMap<String, usize>,
    /// The global functions with their parameters and the script that has them.
    pub functions: IndexMap<String, (String, String)>,
}

/// The scripts that something was found out from: it holds until one of them is another.
type Stamp = Vec<(u32, u32, bool)>;

#[derive(Default)]
pub(super) struct LibraryCache {
    library: Mutex<Option<(Stamp, Arc<Library>)>>,
    names: Mutex<HashMap<DocId, (Stamp, Arc<Names>)>>,
}

fn stamp(scripts: &[&Script]) -> Stamp {
    scripts.iter().map(|script| (script.id, script.revision, script.is_known())).collect()
}

impl Script {
    /// It is text, or known not to become it.
    fn is_known(&self) -> bool {
        !matches!(self.content, ScriptContent::NotRead)
    }
}

pub(super) fn starts_with(name: &str, prefix: &str) -> bool {
    to_lower_invariant(name).starts_with(prefix)
}

impl LuaBank {
    /// `aicommon`, or else (Demon's Souls) the first binder of a world, each of which has its own copy.
    pub(super) fn library_container(&self) -> Option<&Container> {
        let has_goal_list = |container: &&Container| {
            container.kind == BinderKind::Map
                && self.scripts_of(container).any(|script| starts_with(&script.entry_name, GOAL_LIST_PREFIX))
        };
        let common = self.containers().find(|container| container.kind == BinderKind::Common);
        common.or_else(|| self.containers().find(has_goal_list))
    }

    /// In a world's binder the goals of its characters aren't part of it.
    pub(super) fn library_scripts(&self) -> Vec<&Script> {
        let Some(container) = self.library_container() else { return Vec::new() };
        let is_shared = |script: &&Script| container.kind == BinderKind::Common || !script.is_goal_script();
        self.scripts_of(container).filter(is_shared).collect()
    }

    /// The simulation uses the same scripts, order and decompiler status
    /// as completion and definition lookup.
    pub(crate) fn simulation_library(&self) -> crate::sim::LuaLibrary {
        let mut library = crate::sim::LuaLibrary::default();
        for script in self.library_scripts() {
            if let Some(text) = script.text() {
                library.add(text.parsed(), !script.is_incomplete);
            }
        }
        library
    }

    pub fn library(&self) -> Arc<Library> {
        let scripts = self.library_scripts();
        let stamp = stamp(&scripts);
        let mut cache = self.library.library.lock();
        if let Some((_, library)) = cache.as_ref().filter(|(of, _)| *of == stamp) {
            return library.clone();
        }
        let name = self.library_container().map(|container| container.name.clone()).unwrap_or_default();
        let library = Arc::new(Library::new(name, &scripts));
        *cache = Some((stamp, library.clone()));
        library
    }

    pub(super) fn names(&self, container: &Container) -> Arc<Names> {
        let scripts: Vec<_> = self.scripts_of(container).collect();
        let stamp = stamp(&scripts);
        let mut cache = self.library.names.lock();
        if let Some((_, names)) = cache.get(&container.doc).filter(|(of, _)| *of == stamp) {
            return names.clone();
        }
        let names = Arc::new(Names::new(&scripts));
        cache.insert(container.doc, (stamp, names.clone()));
        names
    }
}

impl Library {
    fn new(name: String, scripts: &[&Script]) -> Self {
        let mut library = Self { name, is_read: scripts.iter().all(|script| script.is_known()), ..Self::default() };
        for script in scripts {
            let Some(parse) = script.text().map(|text| text.parse()) else { continue };
            // Where code is missing a function would give a wrong answer
            for (name, function) in parse.tree.iter().flat_map(|tree| tree.global_functions()) {
                let function = parse.tree.as_ref().and_then(|tree| tree.function(function));
                let Some(LuaFunction { parameters, is_vararg, .. }) = function.filter(|_| !script.is_incomplete) else {
                    continue;
                };
                let of =
                    || LibraryFunction { script: script.id, parameters: parameters.clone(), is_vararg: *is_vararg };
                library.functions.entry(name.to_owned()).or_insert_with(of);
            }
            library.constants.extend(list_constants(parse).into_iter().map(|of| (of.name, of.value)));
            for definition in &parse.definitions {
                let Some(name) = &definition.name else { continue };
                let place = (script.id, definition.line);
                library.definitions.entry(name.clone()).or_insert(place);
                if let Some((_, last)) = name.rsplit_once(['.', ':']) {
                    library.definitions.entry(last.to_owned()).or_insert(place);
                }
            }
        }
        library
    }
}

impl Names {
    fn new(scripts: &[&Script]) -> Self {
        let mut names = Self::default();
        for script in scripts {
            let Some(parse) = script.text().map(|text| text.parse()) else { continue };
            // By the tokens, so that a script with a syntax error counts too
            for call in parse.tokens.windows(4) {
                if let [of, colon, method, open] = call {
                    let is_name = |token: &sb_lua::lua_lang::LuaToken| token.kind == LuaTokenKind::Name;
                    if is_name(of) && colon.is(":") && is_name(method) && open.is("(") {
                        *names.methods.entry(parse.text(method).to_owned()).or_default() += 1;
                    }
                }
            }
            let Some(tree) = &parse.tree else { continue };
            for (name, function) in tree.global_functions() {
                let Some(function) = tree.function(function) else { continue };
                let of = || (parameter_list(&function.parameters, function.is_vararg), script.entry_name.clone());
                names.functions.entry(name.to_owned()).or_insert_with(of);
            }
        }
        names
    }
}

/// Makes the scripts of the library into text. The list says why one can't be.
pub(crate) fn read_library(cx: &TaskContext) -> Result<()> {
    let scripts: Vec<_> =
        cx.read(|project| Ok(project.parts.get::<LuaBank>()?.library_scripts().iter().map(|s| s.id).collect()))?;
    read_texts(cx, scripts)
}

/// Those that can't become text are left out.
pub(super) fn read_texts(cx: &TaskContext, scripts: Vec<u32>) -> Result<()> {
    for (done, script) in scripts.iter().enumerate() {
        cx.progress(done, scripts.len())?;
        if read_text(cx, *script).is_err() {
            cx.check()?;
        }
    }
    Ok(())
}

/// What the suggestions and explanations for a script need: the library and the other scripts of its binder.
fn read_names(cx: &TaskContext, script: u32) -> Result<()> {
    let own = cx.read(|project| {
        let bank = project.parts.get::<LuaBank>()?;
        let container = bank.container_of(bank.script(script)?);
        Ok(container.map(|container| container.scripts().to_vec()).unwrap_or_default())
    })?;
    read_texts(cx, own)?;
    read_library(cx)
}

/// Where a script defines a name. `Goal.Activate` is found by either.
fn find(script: &Script, name: &str) -> Option<(u32, usize)> {
    let is_it = |found: &str| {
        let before = found.strip_suffix(name);
        before.is_some_and(|before| before.is_empty() || before.ends_with(['.', ':']))
    };
    let definitions = &script.text()?.parse().definitions;
    let found = definitions.iter().find(|definition| definition.name.as_deref().is_some_and(is_it))?;
    Some((script.id, found.line))
}

/// Shows where a name is defined: in the script itself, in another of its binder, or in the library.
fn go_to_definition(cx: &TaskContext, args: &GoToDefinition) -> Result<()> {
    let others = cx.read(|project| {
        let bank = project.parts.get::<LuaBank>()?;
        let script = bank.script(args.script)?;
        let container = bank.container_of(script);
        let others = container.map(|container| container.scripts().to_vec()).unwrap_or_default();
        Ok((find(script, &args.name).is_none()).then_some(others))
    })?;
    if let Some(others) = others {
        read_texts(cx, others)?;
        let is_found = cx.read(|project| Ok(place_of(project, args, false)?.is_some()))?;
        if !is_found {
            read_library(cx)?;
        }
    }
    cx.edit(|project| match place_of(project, args, true)? {
        Some((script, line)) => LuaView::show_line(project, script, line),
        None => Err(AppError::not_found(text(project, "LUA_Definition_Not_Found", &[&args.name]))),
    })
}

fn place_of(project: &Project, args: &GoToDefinition, in_library: bool) -> Result<Option<(u32, usize)>> {
    let bank = project.parts.get::<LuaBank>()?;
    let script = bank.script(args.script)?;
    let others = bank.container_of(script).into_iter().flat_map(|container| bank.scripts_of(container));
    let mut seen = HashSet::from([script.id]);
    let mut own = std::iter::once(script).chain(others.filter(|other| seen.insert(other.id)));
    let found = own.find_map(|script| find(script, &args.name));
    Ok(found.or_else(|| bank.library().definitions.get(&args.name).copied().filter(|_| in_library)))
}
