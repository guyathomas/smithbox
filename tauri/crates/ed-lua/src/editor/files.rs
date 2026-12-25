//! The list of the binders and their scripts (`LuaFileList.cs`).

use std::collections::HashMap;
use std::sync::Arc;

use ed_param::bank::ParamBanks;
use sb_contract::list::{ListContent, ListSelection, SelectMode, VanillaStatus};
use sb_contract::{DocId, ListRow, ListSource, Project, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use sb_edit::Edit;
use sb_project::project_model::{AliasType, ProjectModel};
use sb_settings::{Localization, Settings};
use serde::Deserialize;
use serde_json::Value as Json;
use ts_rs::TS;

use sb_contract::event::ViewChange;

use super::structs::delete_refusal;
use super::view::LuaView;
use super::{words, BinderKind, Container, Contents, LuaBank, Script};
use crate::sim::{all_users, NPC_THINK_PARAM};

pub(super) fn register(r: &mut Registry) {
    r.list("lua/files", Arc::new(FileList));
    r.edit("lua/files/unfold", |project, args: Unfold| unfold(project, args));
}

/// The most rows of NpcThinkParam that a tooltip names.
const MOST_USERS: usize = 30;

const KINDS: [BinderKind; 5] =
    [BinderKind::Battle, BinderKind::Logic, BinderKind::Common, BinderKind::Map, BinderKind::Other];

/// The headings have the last ids that there are, which no object gets.
fn row_of_kind(kind: BinderKind) -> u32 {
    u32::MAX - kind as u32
}

fn kind_of_row(row: u32) -> Option<BinderKind> {
    KINDS.get((u32::MAX - row) as usize).copied()
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "UnfoldLuaFiles")]
pub struct Unfold {
    /// A row of `lua/files`: a binder or the heading of a kind.
    pub row: u32,
    pub open: bool,
}

fn unfold(project: &mut Project, args: Unfold) -> Result<()> {
    LuaView::change(project, ViewChange::Filter, |view| match (kind_of_row(args.row), args.open) {
        (Some(kind), true) => drop(view.folded_kinds.remove(&kind)),
        (Some(kind), false) => drop(view.folded_kinds.insert(kind)),
        (None, true) => drop(view.unfolded.insert(DocId(args.row))),
        (None, false) => drop(view.unfolded.remove(&DocId(args.row))),
    })
}

/// The rows of NpcThinkParam, by the goals that they use.
type Users = HashMap<i32, Vec<(i32, String)>>;

/// They hold until the param is another.
#[derive(Default)]
pub(super) struct UsersCache {
    of: Option<(DocId, u32)>,
    users: Arc<Users>,
}

fn users(project: &Project, bank: &LuaBank) -> Arc<Users> {
    let Ok(banks) = project.parts.get::<ParamBanks>() else { return Arc::default() };
    let param = banks.primary.get(NPC_THINK_PARAM);
    let of = param.and_then(|param| Some((param.id, project.documents().version(param.id)?)));
    let mut cache = bank.users.lock();
    if cache.of != of {
        *cache = UsersCache { of, users: Arc::new(all_users(banks)) };
    }
    cache.users.clone()
}

/// `lua/files`, without arguments: the kinds as headings, the binders of each, and the scripts of those that are unfolded. A binder
/// with one script stands for that. Cells: the name, a star when it isn't saved, the character, its alias, who uses the goal, all of
/// them for the tooltip, why it couldn't be read, what the next save does with it, and why its script can't be deleted.
struct FileList;

/// What the search leaves of a binder: all of it, or some of its scripts.
struct Listed<'a> {
    container: &'a Container,
    scripts: Vec<u32>,
}

struct Files<'a> {
    project: &'a Project,
    bank: &'a LuaBank,
    model: &'a ProjectModel,
    view: &'a LuaView,
    users: Arc<Users>,
    settings: Arc<Settings>,
}

/// The goal and the character of a row. A binder with many goals has them on its scripts.
struct Of {
    goal: Option<i32>,
    character: Option<String>,
}

impl Of {
    fn container(container: &Container) -> Self {
        let has = !container.kind.holds_many_goals();
        Self { goal: container.goal_id().filter(|_| has), character: container.character().filter(|_| has) }
    }

    fn script(script: &Script) -> Self {
        Self { goal: script.goal_id, character: script.character.clone() }
    }
}

impl<'a> Files<'a> {
    fn new(project: &'a Project) -> Result<Self> {
        let (bank, settings) = (project.parts.get::<LuaBank>()?, project.shared.get::<Settings>());
        let users = match settings.lua_editor.LuaEditor_File_List_Display_Users {
            true => users(project, bank),
            false => Arc::default(),
        };
        Ok(Self { project, bank, model: project.parts.get()?, view: project.parts.get()?, users, settings })
    }

    fn status(&self, container: &Container) -> VanillaStatus {
        match container.is_new() {
            true => VanillaStatus::Added,
            false => self.model.files.status(&container.path),
        }
    }

    fn users_of(&self, goal: Option<i32>) -> &[(i32, String)] {
        goal.and_then(|goal| self.users.get(&goal)).map(Vec::as_slice).unwrap_or_default()
    }

    fn alias(&self, character: Option<&str>) -> &str {
        character.and_then(|character| self.model.aliases.name(AliasType::Characters, character)).unwrap_or_default()
    }

    /// Whether the search finds it by its name, its character or who uses it.
    fn matches(&self, filter: &Filter, name: &str, of: &Of, status: &dyn Fn() -> VanillaStatus) -> bool {
        if filter.is_empty() {
            return true;
        }
        let character = of.character.as_deref();
        let users: Vec<_> = self.users_of(of.goal).iter().map(|(_, name)| name.as_str()).collect();
        let alias = format!("{} {} {}", character.unwrap_or_default(), self.alias(character), users.join(" "));
        filter.matches(&Candidate::new(name).alias(alias.trim()).status(status))
    }

    fn matches_container(&self, container: &Container, filter: &Filter) -> bool {
        self.matches(filter, &container.name, &Of::container(container), &|| self.status(container))
    }

    fn is_leaf(container: &Container) -> bool {
        container.scripts().len() == 1
    }

    fn listed(&self, container: &'a Container, filter: &Filter) -> Option<Listed<'a>> {
        if self.matches_container(container, filter) {
            let is_open = !Self::is_leaf(container) && self.view.unfolded.contains(&container.doc);
            let scripts = container.scripts().iter().copied().filter(|_| is_open).collect();
            return Some(Listed { container, scripts });
        }
        if !container.kind.holds_many_goals() {
            return None;
        }
        let status = |script: &Script| container.script_status(script, self.status(container));
        let is_match =
            |script: &&Script| self.matches(filter, &script.entry_name, &Of::script(script), &|| status(script));
        let scripts: Vec<_> = self.bank.scripts_of(container).filter(is_match).map(|script| script.id).collect();
        (!scripts.is_empty()).then_some(Listed { container, scripts })
    }

    fn row(&self, words: &Localization, filter: &Filter, id: u32) -> ListRow {
        if let Some(kind) = kind_of_row(id) {
            let of_kind = self.bank.containers().filter(|container| container.kind == kind);
            let count = of_kind.filter(|container| self.listed(container, filter).is_some()).count();
            let name = format!("{} ({count})", words.get(kind.name_key()));
            let open = Some(!self.view.folded_kinds.contains(&kind) || !filter.is_empty());
            return ListRow { heading: true, open, ..ListRow::new(id, vec![name]) };
        }
        if let Ok(container) = self.bank.container(DocId(id)) {
            return self.container_row(words, filter, container);
        }
        match self.bank.script(id) {
            Ok(script) => self.script_row(words, script),
            Err(_) => ListRow::gone(id),
        }
    }

    fn cells(&self, words: &Localization, name: &str, of: &Of) -> Vec<String> {
        let users = self.users_of(of.goal);
        let named = users.iter().find(|(_, name)| !name.is_empty()).map(|(_, name)| name.clone());
        let mut shown = named.or_else(|| Some(users.first()?.0.to_string())).unwrap_or_default();
        if users.len() > 1 {
            shown += &format!(" (+{})", users.len() - 1);
        }
        let mut all: Vec<_> =
            users.iter().take(MOST_USERS).map(|(id, name)| format!("{id}  {name}").trim_end().to_owned()).collect();
        if let Some(more) = users.len().checked_sub(MOST_USERS).filter(|more| *more > 0) {
            all.push(words.format("LUA_FileList_Users_More", &[&more]));
        }
        let character = of.character.as_deref();
        let alias = match self.settings.lua_editor.LuaEditor_File_List_Display_Aliases {
            true => self.alias(character),
            false => "",
        };
        vec![
            name.to_owned(),
            String::new(),
            character.unwrap_or_default().to_owned(),
            alias.to_owned(),
            shown,
            all.join("\n"),
        ]
    }

    fn container_row(&self, words: &Localization, filter: &Filter, container: &Container) -> ListRow {
        let is_unsaved = self.project.documents().is_unsaved(container.doc) || container.is_reverting;
        let only = self.bank.scripts_of(container).next().filter(|_| Self::is_leaf(container));
        let mut cells = self.cells(words, &container.name, &Of::container(container));
        if is_unsaved {
            cells[1].push('*');
        }
        cells.push(match &container.contents {
            Contents::Failed(error) => error.message.clone(),
            _ => String::new(),
        });
        cells.push(match () {
            () if container.is_reverting => words.get("LUA_FileList_Reverting").to_owned(),
            () => String::new(),
        });
        cells.push(
            only.and_then(|script| delete_refusal(self.bank, script))
                .map_or(String::new(), |key| words.get(key).into()),
        );
        let is_open = !Self::is_leaf(container)
            && (self.view.unfolded.contains(&container.doc) || !self.matches_container(container, filter));
        let shown = self.view.container() == Some(container.doc);
        let selected = shown && !(is_open && container.is_read());
        ListRow {
            vanilla: self.status(container),
            depth: 1,
            open: (!Self::is_leaf(container)).then_some(is_open),
            selected,
            active: selected,
            ..ListRow::new(container.doc.0, cells)
        }
    }

    fn script_row(&self, words: &Localization, script: &Script) -> ListRow {
        let container = self.bank.container_of(script);
        let of = match container.is_some_and(|container| container.kind.holds_many_goals()) {
            true => Of::script(script),
            false => Of { goal: None, character: None },
        };
        let mut cells = self.cells(words, &script.entry_name, &of);
        if script.is_unsaved() {
            cells[1].push('*');
        }
        cells.push(script.failure().map(|error| error.message.clone()).unwrap_or_default());
        cells.push(String::new());
        cells.push(delete_refusal(self.bank, script).map_or(String::new(), |key| words.get(key).into()));
        let selected = self.view.shown(self.bank).is_some_and(|shown| shown.id == script.id);
        let vanilla = container.map(|container| container.script_status(script, self.status(container)));
        ListRow {
            vanilla: vanilla.unwrap_or_default(),
            depth: 2,
            selected,
            active: selected,
            ..ListRow::new(script.id, cells)
        }
    }
}

impl ListSource for FileList {
    fn build(&self, project: &Project, _args: &Json) -> Result<ListContent> {
        let files = Files::new(project)?;
        let filter = files.view.filter();
        let mut rows = Vec::new();
        for kind in KINDS {
            let of_kind = files.bank.containers().filter(|container| container.kind == kind);
            let listed: Vec<_> = of_kind.filter_map(|container| files.listed(container, &filter)).collect();
            if listed.is_empty() {
                continue;
            }
            rows.push(row_of_kind(kind));
            if files.view.folded_kinds.contains(&kind) && filter.is_empty() {
                continue;
            }
            for Listed { container, scripts } in listed {
                rows.push(container.doc.0);
                rows.extend(scripts);
            }
        }
        Ok(ListContent { rows, docs: Vec::new() })
    }

    fn rows(&self, project: &Project, _args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let (files, words) = (Files::new(project)?, words(project));
        let filter = files.view.filter();
        Ok(ids.iter().map(|id| files.row(&words, &filter, *id)).collect())
    }

    fn select(&self, project: &mut Project, _args: &Json, selection: ListSelection) -> Result<()> {
        let row = match selection.mode {
            SelectMode::Replace => selection.active.or(selection.ids.first().copied()),
            SelectMode::Add | SelectMode::Toggle => None,
        };
        let Some(row) = row.filter(|row| kind_of_row(*row).is_none()) else { return Ok(()) };
        match project.parts.get::<LuaBank>()?.script(row) {
            Ok(_) => LuaView::select_script(project, row),
            Err(_) => LuaView::select_container(project, DocId(row)),
        }
    }
}
