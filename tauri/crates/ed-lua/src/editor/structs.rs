//! Making, copying and deleting whole scripts with their goals (`LuaScriptCommands.cs`). A goal is made of the script, a constant
//! in a list script of the library, and for some games an entry of the binder's goal table.
//!
//! Unlike in the C#, each is one step that can be undone.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sb_contract::{AppError, Description, DocId, Project, Registry, Result, TaskContext};
use sb_edit::{DocKey, Edit, UnsavedRule};
use sb_lua::lua_lang::structure::{
    battle_template, copy_constant_name, copy_registration_name, defined_functions, insert_lines, is_identifier,
    list_constants, logic_template, owns_goal, registrations, remove_lines, rename_id, rename_ids, rename_script,
    LuaListConstant, GOAL_LIST_PREFIX, LOGIC_LIST_PREFIX,
};
use sb_project::vfs::VfsPath;
use sb_scripts::luainfo::Goal;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::actions::{change_files, set_text, Change};
use super::containers::{goal_id_of, is_same_name, no_container};
use super::library::{read_library, read_texts, starts_with, OfScript};
use super::loading::open;
use super::view::LuaView;
use super::{text, words, BinderKind, Container, Contents, Goals, LuaBank, Origin, Script, Template, EDITOR, HISTORY};
use crate::sim::format_number;

pub(super) fn register(r: &mut Registry) {
    r.task("lua/new/prepare", |cx: TaskContext, args: NewOf| prepare(&cx, &args));
    r.query("lua/new/id", |project, args: NewOf| suggest_id(project, &args));
    r.query("lua/new/plan", |project, args: NewScript| plan_state(project, &args));
    r.edit("lua/new/apply", |project, args: NewScript| add_script(project, &args));
    r.query("lua/delete/plan", |project, args: OfScript| delete_state(project, args.script));
    r.edit("lua/delete/apply", |project, args: DeleteScript| delete_script(project, args));
}

/// What a new script is made from.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "NewLuaScriptOf")]
pub struct NewOf {
    /// The script to copy. Null for one that only waits.
    pub copy_of: Option<u32>,
    pub kind: NewKind,
    /// The map's binder that it goes into. Null for a binder of its own.
    pub into: Option<DocId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "NewLuaScriptKind")]
pub enum NewKind {
    Battle,
    Logic,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "NewLuaScript")]
pub struct NewScript {
    pub of: NewOf,
    /// Of the goal, as it is typed.
    pub id: String,
    /// The start of the names in it. A copy keeps its own.
    pub name: String,
}

/// What a new script would add.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "LuaPlanState")]
pub struct PlanState {
    /// Why it can't be made.
    pub refusal: Option<String>,
    pub adds: Vec<String>,
    /// No goal of the original was found, so that only the script is copied.
    pub without_goal: bool,
}

/// What deleting a script does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "LuaDeleteState")]
pub struct DeleteState {
    pub refusal: Option<String>,
    /// What becomes of its file.
    pub hint: String,
    /// The goals of the binder's table that go with it.
    pub goals: Vec<String>,
    /// The constants that can go too.
    pub constants: Vec<String>,
    /// Whether they usually should: another map can use those of the game.
    pub suggests_constants: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "DeleteLuaScript")]
pub struct DeleteScript {
    pub script: u32,
    pub constants: bool,
}

struct Constant {
    /// The script that gets it, and the line that it goes behind.
    list: u32,
    after_line: usize,
    name: String,
    value: f64,
}

/// What a new script is made of.
struct Plan {
    entry_name: String,
    text: String,
    constants: Vec<Constant>,
    /// The entries for a table.
    goals: Vec<Goal>,
    place: Place,
}

enum Place {
    /// In a binder, at this place.
    Into { binder: DocId, index: usize },
    /// In a new one like this one.
    New { template: DocId, name: String, path: VfsPath },
}

/// The goals that belong to a script.
#[derive(Default)]
struct ScriptGoals {
    /// With the list scripts that have them.
    constants: Vec<(u32, LuaListConstant)>,
    of_table: Vec<Goal>,
}

/// Which scripts are looked at for a list.
#[derive(Clone, Copy)]
enum Lists {
    /// Those of `aicommon` (Elden Ring has more than one), and those of this binder when it has its own copy of them.
    For(Option<DocId>),
    /// Also those of all maps, because an ID and a name must be free in all of them.
    All,
}

fn is_common(container: &Container) -> bool {
    starts_with(&container.name, "aicommon")
}

fn prefix(logic: bool) -> &'static str {
    if logic {
        LOGIC_LIST_PREFIX
    } else {
        GOAL_LIST_PREFIX
    }
}

/// Why a script can't be deleted, as a localization key.
pub(super) fn delete_refusal(bank: &LuaBank, script: &Script) -> Option<&'static str> {
    let container = bank.container_of(script)?;
    match () {
        () if !script.is_goal_script() => Some("LUA_Struct_Not_Goal_Script"),
        () if container.kind.holds_many_goals() => (container.scripts().len() < 2).then_some("LUA_Struct_Delete_Last"),
        () if container.is_reverting => Some("LUA_Struct_Delete_Reverting"),
        () if container.origin == Origin::Game => Some("LUA_Struct_Delete_Vanilla"),
        () => None,
    }
}

/// The lookups that the plans share.
struct Planner<'a> {
    bank: &'a LuaBank,
    words: Arc<Localization>,
}

type Planned<T> = std::result::Result<T, String>;

impl<'a> Planner<'a> {
    fn new(project: &'a Project) -> Result<Self> {
        Ok(Self { bank: project.parts.get()?, words: words(project) })
    }

    fn told(&self, key: &str) -> String {
        self.words.get(key).to_owned()
    }

    fn list_scripts(&self, logic: bool, of: Lists) -> impl Iterator<Item = &'a Script> {
        let has = move |container: &&Container| {
            is_common(container)
                || match of {
                    Lists::For(own) => own == Some(container.doc),
                    Lists::All => container.kind == BinderKind::Map,
                }
        };
        let bank = self.bank;
        let is_list = move |script: &&Script| {
            starts_with(&script.entry_name, prefix(logic))
                && script.text().is_some_and(|text| text.parse().tree.is_some())
        };
        bank.containers().filter(has).flat_map(|container| bank.scripts_of(container)).filter(is_list)
    }

    fn constants_of(script: &Script) -> Vec<LuaListConstant> {
        script.text().map(|text| list_constants(text.parse())).unwrap_or_default()
    }

    /// The list that a new constant goes into: `goal_list.lua`, that of the binder itself first.
    fn main_list(&self, logic: bool, own: Option<DocId>) -> Option<&'a Script> {
        let mut lists: Vec<_> = self.list_scripts(logic, Lists::For(own)).collect();
        lists.sort_by_key(|script| Some(script.container) != own);
        let main = format!("{}.lua", prefix(logic));
        lists.iter().find(|script| is_same_name(&script.entry_name, &main)).or(lists.first()).copied()
    }

    fn goals_of(&self, script: &Script) -> ScriptGoals {
        let mut goals = ScriptGoals::default();
        let Some(parse) = script.text().map(|text| text.parse()).filter(|parse| parse.tree.is_some()) else {
            return goals;
        };
        let registered: HashSet<_> = registrations(parse).into_iter().map(|of| of.constant).collect();
        let of_logic = script.kind == BinderKind::Logic;
        for logic in [false, true] {
            for list in self.list_scripts(logic, Lists::For(Some(script.container))) {
                for constant in Self::constants_of(list) {
                    let has_id = script.goal_id.is_some_and(|id| f64::from(id) == constant.value);
                    let is_own = registered.contains(&constant.name) || logic == of_logic && has_id;
                    if is_own && !goals.constants.iter().any(|(_, other)| other.name == constant.name) {
                        goals.constants.push((list.id, constant));
                    }
                }
            }
        }
        let table = self.bank.container_of(script).and_then(|container| container.goals.list.as_ref());
        let functions = defined_functions(parse);
        goals.of_table = table
            .into_iter()
            .flat_map(|table| table.iter())
            .filter(|goal| owns_goal(goal, &functions))
            .cloned()
            .collect();
        goals
    }

    /// A constant can be added when neither its name nor its value stands for something else. It can be there already.
    fn check_constant(&self, logic: bool, name: &str, value: f64) -> Planned<()> {
        for list in self.list_scripts(logic, Lists::All) {
            for constant in Self::constants_of(list) {
                if constant.name == name && constant.value != value {
                    let args: [&dyn sb_settings::localization::Argument; 3] =
                        [&name, &format_number(constant.value), &list.entry_name];
                    return Err(self.words.format("LUA_Struct_Constant_Taken", &args));
                }
                if constant.name != name && constant.value == value {
                    let args: [&dyn sb_settings::localization::Argument; 3] =
                        [&format_number(value), &constant.name, &list.entry_name];
                    return Err(self.words.format("LUA_Struct_Id_Taken", &args));
                }
            }
        }
        Ok(())
    }

    fn check_goals(&self, binder: &Container, goals: &[Goal]) -> Planned<()> {
        let table = binder.goals.list.iter().flat_map(|table| table.iter());
        for of_table in table {
            if goals.iter().any(|goal| goal.id == of_table.id || goal.name == of_table.name) {
                return Err(self.words.format("LUA_Struct_Goal_Taken", &[&of_table.id, &of_table.name, &binder.name]));
            }
        }
        Ok(())
    }

    fn into(&self, binder: &Container, index: usize, entry_name: &str) -> Planned<Place> {
        if self.bank.scripts_of(binder).any(|script| is_same_name(&script.entry_name, entry_name)) {
            return Err(self.words.format("LUA_Struct_Entry_Taken", &[&entry_name, &binder.name]));
        }
        Ok(Place::Into { binder: binder.doc, index })
    }

    /// A binder like another, in the same folder.
    fn new_binder(&self, template: &Container, name: String) -> Planned<Place> {
        let file = template.path.file_name();
        let extensions = file.find('.').map_or("", |dot| &file[dot..]);
        let path = template.path.parent().join(&format!("{name}{extensions}")).map_err(|error| error.to_string())?;
        if self.bank.find(&name).is_some() || !self.bank.is_free(&path) {
            return Err(self.words.format("LUA_Struct_Binder_Taken", &[&name]));
        }
        Ok(Place::New { template: template.doc, name, path })
    }

    /// The binder that a new one is like: the first of its kind with one script, as only that has a goal to itself.
    fn template(&self, kind: BinderKind) -> Option<&'a Container> {
        let is_like =
            |container: &&Container| container.kind == kind && !container.is_new() && container.scripts().len() == 1;
        self.bank.containers().find(is_like)
    }

    fn plan(&self, new: &NewScript) -> Planned<Plan> {
        let id = new.id.trim().parse::<i32>().ok().filter(|id| *id > 0);
        match new.of.copy_of {
            Some(script) => self.plan_copy(script, id),
            None => self.plan_new(new, id),
        }
    }

    fn plan_copy(&self, script: u32, id: Option<i32>) -> Planned<Plan> {
        let script = self.bank.script(script).map_err(|error| error.message)?;
        let container = self.bank.container_of(script).ok_or_else(|| no_container().message)?;
        if !script.is_goal_script() {
            return Err(self.told("LUA_Struct_Not_Goal_Script"));
        }
        let no_goal = || self.words.format("LUA_Struct_No_Goal_Id", &[&script.entry_name]);
        let old_id = script.goal_id.ok_or_else(no_goal)?;
        let id = id.ok_or_else(|| self.told("LUA_Struct_Bad_Id"))?;
        if id == old_id {
            return Err(self.told("LUA_Struct_Same_Id"));
        }
        let of_text =
            || script.failure().map_or_else(|| self.told("LUA_Struct_No_Text"), |error| error.message.clone());
        let parse = script.text().ok_or_else(of_text)?.parse();
        if script.is_incomplete {
            return Err(self.told("LUA_Data_Decompile_Incomplete"));
        }
        if !parse.is_valid() {
            return Err(self.told("LUA_Struct_Invalid"));
        }

        let too_high = || self.told("LUA_Struct_Bad_Id");
        let moved =
            |old: i32| i32::try_from(i64::from(old) + i64::from(id) - i64::from(old_id)).map_err(|_| too_high());
        let goals = self.goals_of(script);
        // The IDs that move: the script's, then those of its other goals. A helper 430001 becomes the new one's too
        let mut ids = vec![(old_id, id)];
        for (_, constant) in &goals.constants {
            let value = constant.value;
            let is_id = value.fract() == 0.0 && value > 0.0 && value <= f64::from(i32::MAX);
            if is_id && !ids.iter().any(|(from, _)| *from == value as i32) {
                ids.push((value as i32, moved(value as i32)?));
            }
        }
        // All scripts run in one Lua state, so what is named after an ID that moves needs another name
        let mut renames: HashMap<String, String> = HashMap::new();
        for global in &parse.globals {
            let renamed = rename_ids(global, &ids);
            if renamed != *global {
                renames.insert(global.clone(), renamed);
            }
        }
        let (mut constants, mut of_constants) = (Vec::new(), Vec::new());
        let mut planned: Vec<(String, f64)> = Vec::new();
        for (list, constant) in &goals.constants {
            let value = constant.value + f64::from(id) - f64::from(old_id);
            let name = copy_constant_name(&constant.name, &ids, value);
            let list = self.bank.script(*list).map_err(|error| error.message)?;
            self.check_constant(starts_with(&list.entry_name, LOGIC_LIST_PREFIX), &name, value)?;
            if let Some((other, _)) = planned.iter().find(|(other, taken)| *other != name && *taken == value) {
                let this = self.told("LUA_Struct_This_Copy");
                return Err(self.words.format("LUA_Struct_Id_Taken", &[&format_number(value), other, &this]));
            }
            renames.insert(constant.name.clone(), name.clone());
            of_constants.push((constant.name.clone(), name.clone()));
            planned.push((name.clone(), value));
            if !Self::constants_of(list).iter().any(|other| other.name == name) {
                constants.push(Constant { list: list.id, after_line: constant.last_line, name, value });
            }
        }

        // The names of the table are those of functions: X_Logic, and XBattle for XBattle_Activate
        let renamed = |name: &str| match (renames.get(name), renames.get(&format!("{name}_Activate"))) {
            (Some(new), _) => new.clone(),
            (None, Some(new)) => new.strip_suffix("_Activate").unwrap_or(new).to_owned(),
            (None, None) => rename_ids(name, &ids),
        };
        let mut new_goals = Vec::new();
        for goal in &goals.of_table {
            let logic_interrupt_name = goal.logic_interrupt_name.as_deref().map(renamed);
            new_goals.push(Goal {
                id: moved(goal.id)?,
                name: renamed(&goal.name),
                logic_interrupt_name,
                ..goal.clone()
            });
        }

        let stem = script.entry_name.rsplit_once('.').map_or(&*script.entry_name, |(stem, _)| stem);
        let entry_name = format!("{}.lua", rename_id(stem, old_id, id));
        let place = if container.kind.holds_many_goals() {
            let index = container.scripts().iter().position(|other| *other == script.id).map_or(0, |index| index + 1);
            let place = self.into(container, index, &entry_name)?;
            self.check_goals(container, &new_goals)?;
            place
        } else {
            self.new_binder(container, rename_id(&container.name, old_id, id))?
        };
        let rename_string = |name: &str| copy_registration_name(name, &ids, &of_constants);
        let text = rename_script(parse, rename_string, &renames);
        Ok(Plan { entry_name, text, constants, goals: new_goals, place })
    }

    fn plan_new(&self, new: &NewScript, id: Option<i32>) -> Planned<Plan> {
        let name = new.name.trim();
        if !is_identifier(name) {
            return Err(self.told("LUA_Struct_Bad_Name"));
        }
        let id = id.ok_or_else(|| self.told("LUA_Struct_Bad_Id"))?;
        let logic = new.of.kind == NewKind::Logic;
        let kind = if logic { BinderKind::Logic } else { BinderKind::Battle };
        let into = match new.of.into {
            Some(binder) => Some(self.bank.container(binder).map_err(|error| error.message)?),
            None => None,
        };
        let like = into.or_else(|| self.template(kind)).ok_or_else(|| self.told("LUA_Struct_No_Template"))?;

        // Where the library has them, the goals of a battle are tables
        let library = self.bank.library();
        if !logic && !library.is_read {
            return Err(self.told("LUA_Struct_Reading_Common"));
        }
        let is_table = !logic && library.functions.contains_key("RegisterTableGoal");

        // An ID has as many digits in the names as those of the others: 011000_battle
        let width = self.bank.scripts_of(like).find_map(|script| {
            let place = script.entry_name.find('_')?;
            goal_id_of(&script.entry_name).filter(|_| place > 0).map(|_| place)
        });
        let width = width.unwrap_or(6);
        let stem = format!("{id:0width$}_{}", if logic { "logic" } else { "battle" });
        let entry_name = format!("{stem}.lua");
        let base = format!("{name}{id}");

        let calls = |function: &str| {
            let first = self.bank.scripts_of(like).find(|script| script.kind == kind);
            first.and_then(Script::text).is_some_and(|text| text.as_str().contains(function))
        };
        let registers = match logic {
            true => calls("REGISTER_LOGIC_FUNC("),
            false => !is_table && calls("REGISTER_GOAL("),
        };
        let text = match logic {
            true => logic_template(&base, registers),
            false => battle_template(&base, is_table, registers),
        };

        let mut constants = Vec::new();
        match self.main_list(logic, new.of.into) {
            Some(list) => {
                let name = if logic { format!("LOGIC_ID_{base}") } else { format!("GOAL_{base}_Battle") };
                let value = f64::from(id);
                self.check_constant(logic, &name, value)?;
                if !Self::constants_of(list).iter().any(|other| other.name == name) {
                    constants.push(Constant { list: list.id, after_line: usize::MAX, name, value });
                }
            }
            None if is_table || registers => return Err(self.told("LUA_Struct_No_Goal_List")),
            None => {}
        }
        let goal = match logic {
            true => Some(Goal {
                id,
                name: format!("{base}_Logic"),
                battle_interrupt: false,
                logic_interrupt: true,
                logic_interrupt_name: Some(format!("{base}_Interupt")),
            }),
            false if is_table => None,
            false => Some(Goal {
                id,
                name: format!("{base}Battle"),
                battle_interrupt: true,
                logic_interrupt: false,
                logic_interrupt_name: None,
            }),
        };
        let goals: Vec<_> = goal.into_iter().filter(|_| like.goals.list.is_some()).collect();
        let place = match into {
            Some(binder) => {
                let place = self.into(binder, binder.scripts().len(), &entry_name)?;
                self.check_goals(binder, &goals)?;
                place
            }
            None => self.new_binder(like, stem)?,
        };
        Ok(Plan { entry_name, text, constants, goals, place })
    }

    fn describe(&self, plan: &Plan) -> Vec<String> {
        let entry = &plan.entry_name;
        let mut adds = Vec::new();
        let binder = match &plan.place {
            Place::Into { binder, .. } => {
                let name = self.bank.container(*binder).map(|binder| binder.name.clone()).unwrap_or_default();
                adds.push(self.words.format("LUA_Struct_Adds_Entry", &[entry, &name]));
                name
            }
            Place::New { name, path, .. } => {
                adds.push(self.words.format("LUA_Struct_Adds_Binder", &[&path.as_str(), entry]));
                name.clone()
            }
        };
        for Constant { list, name, value, .. } in &plan.constants {
            let list = self.bank.script(*list).map(|list| list.entry_name.clone()).unwrap_or_default();
            let line = format!("{name} = {}", format_number(*value));
            adds.push(self.words.format("LUA_Struct_Adds_Constant", &[&line, &list]));
        }
        for goal in &plan.goals {
            adds.push(self.words.format("LUA_Struct_Adds_Goal", &[&goal.id, &goal.name, &binder]));
        }
        adds
    }
}

/// Reads what the plans need: the list scripts, the library, the script itself and the binder that a new one is like.
fn prepare(cx: &TaskContext, of: &NewOf) -> Result<()> {
    let common: Vec<_> = cx.read(|project| {
        let bank = project.parts.get::<LuaBank>()?;
        Ok(bank.containers().filter(|container| is_common(container)).map(|container| container.doc).collect())
    })?;
    for container in common {
        try_open(cx, container)?;
    }
    if of.copy_of.is_none() && of.into.is_none() {
        let kind = if of.kind == NewKind::Logic { BinderKind::Logic } else { BinderKind::Battle };
        let of_kind: Vec<_> = cx.read(|project| {
            let bank = project.parts.get::<LuaBank>()?;
            let of_kind = bank.containers().filter(|container| container.kind == kind && !container.is_new());
            Ok(of_kind.map(|container| container.doc).collect())
        })?;
        for container in of_kind {
            try_open(cx, container)?;
            if cx.read(|project| Ok(Planner::new(project)?.template(kind).is_some()))? {
                break;
            }
        }
    }
    let needed = cx.read(|project| {
        let planner = Planner::new(project)?;
        let bank = planner.bank;
        let has_lists = |container: &&Container| is_common(container) || container.kind == BinderKind::Map;
        let is_list = |script: &&Script| {
            [GOAL_LIST_PREFIX, LOGIC_LIST_PREFIX].iter().any(|prefix| starts_with(&script.entry_name, prefix))
        };
        let lists =
            bank.containers().filter(has_lists).flat_map(|container| bank.scripts_of(container)).filter(is_list);
        let mut needed: Vec<_> = lists.map(|script| script.id).chain(of.copy_of).collect();
        if of.copy_of.is_none() {
            let kind = if of.kind == NewKind::Logic { BinderKind::Logic } else { BinderKind::Battle };
            let like = of.into.and_then(|binder| bank.container(binder).ok()).or_else(|| planner.template(kind));
            let first = like.and_then(|like| bank.scripts_of(like).find(|script| script.kind == kind));
            needed.extend(first.map(|script| script.id));
        }
        Ok(needed)
    })?;
    read_texts(cx, needed)?;
    if of.copy_of.is_none() {
        read_library(cx)?;
    }
    Ok(())
}

fn try_open(cx: &TaskContext, container: DocId) -> Result<()> {
    match open(cx, container) {
        Ok(()) => Ok(()),
        // The list says why
        Err(_) => cx.check(),
    }
}

/// A free ID: the next one behind the original's, or a round one behind all of its kind.
fn suggest_id(project: &Project, of: &NewOf) -> Result<i32> {
    let planner = Planner::new(project)?;
    if let Some(script) = of.copy_of {
        let Some(id) = planner.bank.script(script)?.goal_id else { return Ok(0) };
        let mut next = (1..200).filter_map(|more| id.checked_add(more));
        let free = next.find(|id| planner.plan_copy(script, Some(*id)).is_ok());
        return Ok(free.unwrap_or(id.saturating_add(1)));
    }
    let kind = if of.kind == NewKind::Logic { BinderKind::Logic } else { BinderKind::Battle };
    let highest = match of.into {
        Some(binder) => {
            let scripts = planner.bank.scripts_of(planner.bank.container(binder)?);
            scripts.filter(|script| script.kind == kind).filter_map(|script| script.goal_id).max()
        }
        None => {
            let of_kind = planner.bank.containers().filter(|container| container.kind == kind);
            of_kind.filter_map(Container::goal_id).max()
        }
    };
    Ok(highest.map_or(100_000, |highest| (highest / 1000 * 1000).saturating_add(1000)))
}

fn plan_state(project: &Project, new: &NewScript) -> Result<PlanState> {
    let planner = Planner::new(project)?;
    Ok(match planner.plan(new) {
        Ok(plan) => PlanState {
            refusal: None,
            without_goal: plan.constants.is_empty() && plan.goals.is_empty(),
            adds: planner.describe(&plan),
        },
        Err(refusal) => PlanState { refusal: Some(refusal), ..PlanState::default() },
    })
}

/// Adds a script with its goals, and shows it.
fn add_script(project: &mut Project, new: &NewScript) -> Result<u32> {
    project.take_back()?;
    let plan = Planner::new(project)?.plan(new).map_err(AppError::refused)?;
    let key = if new.of.copy_of.is_some() { "LUA_Struct_Duplicate_Title" } else { "LUA_Struct_New_Title" };
    let step = text(project, key, &[]);
    let (script, binder) = match &plan.place {
        Place::Into { binder, .. } => {
            let id = project.new_id();
            let bank = project.parts.get_mut::<LuaBank>()?;
            let container = bank.container(*binder)?;
            let script = Script::made(id, container, plan.entry_name.clone(), plan.text.clone());
            bank.scripts.insert(id, script);
            (id, *binder)
        }
        Place::New { template, name, path } => make_binder(project, &plan, *template, name, path)?,
    };
    let (_, changes) = project.group(HISTORY, Description::new(step.clone()), |project| {
        match plan.place {
            Place::Into { index, .. } => {
                change_files(project, &step, Change::Script { script, index }, true)?;
                if !plan.goals.is_empty() {
                    let old = &project.parts.get::<LuaBank>()?.container(binder)?.goals.list;
                    let goals = old.iter().flat_map(|goals| goals.iter()).chain(&plan.goals).cloned().collect();
                    change_files(project, &step, Change::Goals { doc: binder, goals: Some(Arc::new(goals)) }, true)?;
                }
            }
            Place::New { .. } => drop(change_files(project, &step, Change::Container { doc: binder }, true)?),
        }
        let lists: indexmap::IndexSet<_> = plan.constants.iter().map(|constant| constant.list).collect();
        for list in lists {
            let of_list = plan.constants.iter().filter(|constant| constant.list == list);
            let lines: Vec<_> = of_list
                .map(|constant| (constant.after_line, format!("{} = {}", constant.name, format_number(constant.value))))
                .collect();
            let lines: Vec<_> = lines.iter().map(|(after, line)| (*after, line.as_str())).collect();
            let new = insert_lines(text_of_script(project, list)?.as_str(), &lines);
            set_text(project, list, new)?;
        }
        Ok(())
    })?;
    drop(changes);
    LuaView::select_script(project, script)?;
    let name = project.parts.get::<LuaBank>()?.container(binder)?.name.clone();
    tracing::info!("{}", text(project, "LUA_Struct_Log_Added", &[&plan.entry_name, &name]));
    Ok(script)
}

fn text_of_script(project: &Project, script: u32) -> Result<Arc<super::LuaText>> {
    let text = project.parts.get::<LuaBank>()?.script(script)?.text().cloned();
    text.ok_or_else(|| AppError::not_loaded("The script isn't text yet"))
}

/// A binder that isn't in the list yet. The answer is its script and itself.
fn make_binder(project: &mut Project, plan: &Plan, like: DocId, name: &str, path: &VfsPath) -> Result<(u32, DocId)> {
    let key = DocKey::new(EDITOR, path.as_str());
    // An undone one that a redo could still bring back
    if let Some(old) = project.documents().find(&key) {
        project.close_doc(old)?;
        project.parts.get_mut::<LuaBank>()?.drop_container(old);
    }
    let doc = project.open_doc(key, UnsavedRule::Differs)?;
    let id = project.new_id();
    let bank = project.parts.get_mut::<LuaBank>()?;
    let like = bank.container(like)?;
    let template = match &like.origin {
        // It has no file yet
        Origin::New(template) => template.clone(),
        _ => Template { path: like.path.clone(), stem: like.name.clone() },
    };
    let goals = Goals { list: like.goals.list.as_ref().map(|_| Arc::new(plan.goals.clone())), ..like.goals.clone() };
    let container = Container {
        doc,
        path: path.clone(),
        name: name.to_owned(),
        kind: BinderKind::of(name),
        origin: Origin::New(template),
        in_game: false,
        is_reverting: false,
        contents: Contents::Read(vec![id]),
        saved_goals: Goals::default(),
        goals,
        vanilla: None,
        disk: None,
    };
    bank.scripts.insert(id, Script::made(id, &container, plan.entry_name.clone(), plan.text.clone()));
    bank.containers.insert(doc, container);
    Ok((id, doc))
}

fn delete_state(project: &Project, script: u32) -> Result<DeleteState> {
    let planner = Planner::new(project)?;
    let (bank, words) = (planner.bank, &planner.words);
    let script = bank.script(script)?;
    let container = bank.container_of(script).ok_or_else(no_container)?;
    let goals = planner.goals_of(script);
    let is_one_of_many = container.kind.holds_many_goals();
    let hint = match () {
        () if is_one_of_many => words.format("LUA_Struct_Delete_Entry_Hint", &[&script.entry_name, &container.name]),
        () if container.is_new() => words.format("LUA_Struct_Delete_New_Hint", &[&container.name]),
        () if container.in_game => words.format("LUA_Struct_Delete_Revert_Hint", &[&container.name]),
        () => words.format("LUA_Struct_Delete_Project_Hint", &[&container.name]),
    };
    let of_table = goals.of_table.iter().filter(|_| is_one_of_many);
    let of_list = |(list, constant): &(u32, LuaListConstant)| {
        let list = bank.script(*list).map(|list| list.entry_name.as_str()).unwrap_or_default();
        format!("{} = {}  ({list})", constant.name, format_number(constant.value))
    };
    Ok(DeleteState {
        refusal: delete_refusal(bank, script).map(|key| words.get(key).to_owned()),
        hint,
        goals: of_table
            .map(|goal| words.format("LUA_Struct_Removes_Goal", &[&goal.id, &goal.name, &container.name]))
            .collect(),
        constants: goals.constants.iter().map(of_list).collect(),
        suggests_constants: !container.in_game || container.is_new(),
    })
}

/// Deletes a script: in a binder of many its entry and goals, or else its whole binder. The next save writes that. A file goes into
/// the project's backup folder, and one that the game has too is the game's again.
fn delete_script(project: &mut Project, args: DeleteScript) -> Result<()> {
    project.take_back()?;
    let planner = Planner::new(project)?;
    let bank = planner.bank;
    let script = bank.script(args.script)?;
    if let Some(key) = delete_refusal(bank, script) {
        return Err(AppError::refused(planner.told(key)));
    }
    let container = bank.container_of(script).ok_or_else(no_container)?;
    let (doc, entry_name, binder) = (container.doc, script.entry_name.clone(), container.name.clone());
    let goals = planner.goals_of(script);

    let (mut whole, mut table, mut next) = (None, None, None);
    if container.kind.holds_many_goals() {
        let scripts = container.scripts();
        let place = scripts.iter().position(|other| *other == script.id).unwrap_or_default();
        next = if place > 0 { scripts.get(place - 1) } else { scripts.get(1) }.copied();
        let list = container.goals.list.as_ref().filter(|_| !goals.of_table.is_empty());
        let stays = |goal: &&Goal| !goals.of_table.contains(goal);
        table = list.map(|list| Arc::new(list.iter().filter(stays).cloned().collect::<Vec<_>>()));
    } else if container.in_game && !container.is_new() {
        whole = Some(Change::Override { doc });
    } else {
        whole = Some(Change::Container { doc });
    }
    let was_shown = project.parts.get::<LuaView>()?.shown(bank).is_some_and(|shown| shown.id == args.script);
    let step = planner.told("LUA_Struct_Delete_Title");

    project.group(HISTORY, Description::new(step.clone()), |project| {
        match whole {
            Some(change) => drop(change_files(project, &step, change, false)?),
            None => drop(change_files(project, &step, Change::Script { script: args.script, index: 0 }, false)?),
        }
        if let Some(goals) = table {
            change_files(project, &step, Change::Goals { doc, goals: Some(goals) }, true)?;
        }
        let lists: indexmap::IndexSet<_> = goals.constants.iter().map(|(list, _)| *list).collect();
        for list in lists.into_iter().filter(|_| args.constants) {
            let of_list = goals.constants.iter().filter(|(other, _)| *other == list);
            let lines: Vec<_> = of_list.map(|(_, constant)| (constant.first_line, constant.last_line)).collect();
            let new = remove_lines(text_of_script(project, list)?.as_str(), &lines);
            set_text(project, list, new)?;
        }
        Ok(())
    })?;
    if let Some(next) = next.filter(|_| was_shown) {
        LuaView::select_script(project, next)?;
    }
    tracing::info!("{}", text(project, "LUA_Struct_Log_Deleted", &[&entry_name, &binder]));
    Ok(())
}
