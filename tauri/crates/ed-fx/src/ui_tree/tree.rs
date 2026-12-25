//! `fx/tree`: the states, nodes, configs and actions of an effect (`FxEffectTree.cs`).

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{AppError, DocId, ListRow, ListSource, Project, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use sb_fxmodel::fx_model::{FxEffect, FxNodeKind, FxState, ItemId};
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use ts_rs::TS;

use super::names::Names;
use super::state::{shown, Shown};
use crate::core::FxBank;
use crate::edits::{effect_name, inline_refusal, known_notes, node_infos, text_of, NodeInfo};
use crate::ui_list::{uses_in, FxViews};

pub(super) fn register(r: &mut Registry) {
    r.list("fx/tree", Arc::new(Tree));
    r.query("fx/tree/info", |project, args: OfFxTree| info(project, args.view));
}

// ---- Rows ----

/// The rows with the states of a node.
const HEADING: u32 = 1 << 31;
/// In Dark Souls an item can be in several places. The other rows than the first count here.
const AGAIN: u32 = 1 << 24;
const ITEM: u32 = AGAIN - 1;
/// Files with a node in itself end here.
const DEEPEST: u8 = 60;

pub(super) fn heading_of(owner: ItemId) -> u32 {
    u32::from(owner) | HEADING
}

fn item_of(row: u32) -> Option<ItemId> {
    (row & HEADING == 0).then(|| ItemId::from(row & ITEM))
}

/// The root, all configs and all lists of states. The rest is closed until it is opened.
pub(super) fn is_open_at_first(effect: &FxEffect, root: Option<ItemId>, row: u32) -> bool {
    match item_of(row) {
        None => true,
        item => item == root || item.is_some_and(|item| effect.config(item).is_some()),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "FxTreeKind")]
enum Kind {
    /// The heading of a list of states.
    States,
    State,
    Exit,
    Node,
    Config,
    Action,
    /// Of an action by another, in the older games.
    Call,
}

struct Line {
    row: u32,
    kind: Kind,
    depth: u8,
    /// The line that it is under.
    parent: Option<usize>,
    /// None if there is nothing below it.
    open: Option<bool>,
    /// Among its siblings.
    index: usize,
    count: usize,
    /// Whether playback leaves it out because of a node above it.
    is_under_hidden: bool,
}

struct Walk<'a> {
    shown: &'a Shown<'a>,
    /// For a search everything is looked at.
    all: bool,
    seen: HashMap<ItemId, u32>,
    lines: Vec<Line>,
}

/// Where the next line goes.
#[derive(Clone, Copy)]
struct Under {
    parent: Option<usize>,
    depth: u8,
    is_hidden: bool,
}

impl Walk<'_> {
    fn of(shown: &Shown, all: bool) -> Vec<Line> {
        let mut walk = Walk { shown, all, seen: HashMap::new(), lines: Vec::new() };
        let Some(root) = shown.root else { return Vec::new() };
        let top = Under { parent: None, depth: 0, is_hidden: false };
        let effect = shown.effect;
        let has_states = |id: ItemId| effect.node(id).is_some_and(|node| node.states.is_some());
        let children = effect.node(root).map(|node| node.children).unwrap_or_default();
        // Else they are with the nodes that have them
        if !has_states(root) && !children.into_iter().any(has_states) {
            walk.states(root, &shown.states, top);
        }
        walk.node(root, (0, 1), top);
        walk.lines
    }

    /// Adds a line, and says where what is below it goes, unless it is closed.
    fn add(&mut self, row: u32, kind: Kind, (index, count): (usize, usize), under: Under, more: bool) -> Option<Under> {
        let effect = self.shown.effect;
        let is_open = || {
            let known = self.shown.tree.folds.get(&row).copied();
            self.all || known.unwrap_or_else(|| is_open_at_first(effect, self.shown.root, row))
        };
        let open = (more && under.depth < DEEPEST).then(is_open);
        self.lines.push(Line {
            row,
            kind,
            depth: under.depth,
            parent: under.parent,
            open,
            index,
            count,
            is_under_hidden: under.is_hidden,
        });
        let below = Under { parent: Some(self.lines.len() - 1), depth: under.depth + 1, ..under };
        open.filter(|open| *open).map(|_| below)
    }

    /// The number of the row. None for one more than there can be.
    fn row(&mut self, item: ItemId) -> Option<u32> {
        let seen = self.seen.entry(item).or_default();
        let again = *seen;
        *seen += 1;
        (again < 128 && u32::from(item) <= ITEM).then(|| u32::from(item) | (again * AGAIN))
    }

    fn item(&mut self, item: ItemId, kind: Kind, at: (usize, usize), under: Under, more: bool) -> Option<Under> {
        let row = self.row(item)?;
        self.add(row, kind, at, under, more)
    }

    fn states(&mut self, owner: ItemId, states: &[FxState], under: Under) {
        let count = states.len();
        let Some(under) = self.add(heading_of(owner), Kind::States, (0, count), under, count > 0) else { return };
        for state in states {
            let more = !state.transitions.is_empty() || !state.actions.is_empty();
            let Some(under) = self.item(state.id, Kind::State, (state.index, count), under, more) else { continue };
            let exits = state.transitions.len();
            for (index, exit) in state.transitions.iter().enumerate() {
                self.item(exit.id, Kind::Exit, (index, exits), under, false);
            }
            self.actions(&state.actions, Kind::Action, under);
        }
    }

    fn actions(&mut self, actions: &[ItemId], kind: Kind, under: Under) {
        let count = actions.len();
        for (index, id) in actions.iter().enumerate() {
            let calls = if let FxEffect::Fxr(effect) = &**self.shown.effect {
                // An empty slot isn't worth a row
                let is_empty = |action: &sb_fx::fxr3::FxrAction| {
                    action.r#type == 0
                        && action.fields1.is_empty()
                        && action.fields2.is_empty()
                        && action.properties1.is_empty()
                        && action.properties2.is_empty()
                };
                if effect.action(*id).is_none_or(is_empty) {
                    continue;
                }
                Vec::new()
            } else {
                self.shown.effect.action(*id).map(|action| action.calls).unwrap_or_default()
            };
            if let Some(under) = self.item(*id, kind, (index, count), under, !calls.is_empty()) {
                self.actions(&calls, Kind::Call, under);
            }
        }
    }

    fn node(&mut self, id: ItemId, at: (usize, usize), under: Under) {
        let Some(node) = self.shown.effect.node(id) else { return };
        let configs = node.configs.unwrap_or_default();
        let states = node.states.unwrap_or_default();
        let more = !(node.actions.is_empty() && configs.is_empty() && node.children.is_empty() && states.is_empty());
        let Some(mut under) = self.item(id, Kind::Node, at, under, more) else { return };
        under.is_hidden |= self.shown.tree.hidden.contains(&(self.shown.entry.id(), id));
        if !states.is_empty() {
            self.states(id, &states, under);
        }
        self.actions(&node.actions, Kind::Action, under);
        for (index, config) in configs.iter().enumerate() {
            if let Some(under) = self.item(config.id, Kind::Config, (index, configs.len()), under, true) {
                self.actions(&config.actions, Kind::Action, under);
            }
        }
        for (index, child) in node.children.iter().enumerate() {
            self.node(*child, (index, node.children.len()), under);
        }
    }
}

#[derive(Debug, Deserialize, TS)]
struct OfFxTree {
    view: u32,
}

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "FxTreeArgs")]
struct Args {
    view: u32,
    #[serde(default)]
    text: String,
    #[serde(default)]
    exact: bool,
}

/// The lines that a search leaves, and which of them match.
fn lines(project: &Project, shown: &Shown, args: &Args) -> (Vec<Line>, HashSet<u32>) {
    let filter = Filter::parse(&args.text, args.exact);
    if filter.is_empty() {
        return (Walk::of(shown, false), HashSet::new());
    }
    let mut lines = Walk::of(shown, true);
    let texts = search_texts(project, shown, &lines);
    let matches = |line: &Line| {
        let text = item_of(line.row).and_then(|item| texts.get(&item));
        text.is_some_and(|text| filter.matches(&Candidate::new(text)))
    };
    let found: HashSet<u32> = lines.iter().filter(|line| matches(line)).map(|line| line.row).collect();
    let mut is_kept = vec![false; lines.len()];
    for index in (0..lines.len()).rev() {
        is_kept[index] |= found.contains(&lines[index].row);
        if let Some(parent) = lines[index].parent.filter(|_| is_kept[index]) {
            is_kept[parent] = true;
        }
    }
    let mut kept = is_kept.into_iter();
    lines.retain(|_| kept.next().unwrap_or(false));
    (lines, found)
}

/// What a search looks at. In the newer games these are the nodes, with what is in them; in the others every row.
fn search_texts(project: &Project, shown: &Shown, lines: &[Line]) -> HashMap<ItemId, String> {
    let names = Names(text_of(project));
    let FxEffect::Fxr(effect) = &**shown.effect else {
        let text = |line: &Line| {
            let item = item_of(line.row)?;
            Some((item, names.item(shown.effect, item)?))
        };
        return lines.iter().filter_map(text).collect();
    };
    let notes = known_notes(project, shown.entry.id(), effect);
    let mut infos = infos(project, shown);
    let mut resources: HashMap<ItemId, Vec<i32>> = HashMap::new();
    for used in uses_in(shown.effect) {
        resources.entry(used.action).or_default().push(used.id);
    }
    let text = |line: &Line| {
        let item = item_of(line.row).filter(|_| line.kind == Kind::Node)?;
        let node = shown.effect.node(item)?;
        let summary = infos.remove(&item).and_then(|info| info.summary);
        let mut parts = vec![names.node(&node)];
        parts.extend(summary);
        parts.extend(notes.get(&item).cloned());
        let configs = node.configs.iter().flatten().flat_map(|config| &config.actions);
        for action in node.actions.iter().chain(configs) {
            parts.extend(shown.effect.action(*action).and_then(|action| action.name));
            parts.extend(resources.get(action).into_iter().flatten().map(|id| format!("{id} s{id:05}")));
        }
        Some((item, parts.join(" ")))
    };
    lines.iter().filter_map(text).collect()
}

fn infos(project: &Project, shown: &Shown) -> HashMap<ItemId, NodeInfo> {
    let infos = node_infos(project, shown.entry.id(), shown.state as i32).unwrap_or_default();
    infos.into_iter().map(|info| (info.node, info)).collect()
}

// ---- What the menus have to know ----

/// A row of the tree, for its menu.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxTreeItem")]
struct Item {
    /// None for the heading of states, whose `near` is one of them.
    #[ts(type = "number | null")]
    item: Option<ItemId>,
    #[ts(type = "number | null")]
    near: Option<ItemId>,
    kind: Kind,
    /// The name without what the label adds.
    name: String,
    index: usize,
    /// Of its siblings, itself among them.
    count: usize,
    /// Of a node: whether it can be moved, copied and deleted. The root can't.
    is_editable: bool,
    /// Of a node: whether it is hidden itself.
    is_hidden: bool,
    note: String,
    /// The effect that a Proxy node starts.
    proxy: Option<Proxy>,
    /// Under Levels of Detail the order says how near the camera is.
    is_level: bool,
    /// Of a call: whether it is one of a fixed number of values.
    is_fixed: bool,
    /// Of a state: whether its configs are previewed.
    is_previewed: bool,
    /// Of a config: the states that use it. None if the node doesn't say.
    states: Option<Vec<usize>>,
    /// Of an action of the newer games: its type, and the slot that others of its kind go into.
    action_type: Option<i32>,
    slot: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxProxy")]
struct Proxy {
    id: i32,
    name: String,
    /// Whether it is another effect of the project.
    can_open: bool,
    /// Why its nodes can't be put in the place of the node: a part of a key.
    refusal: Option<String>,
}

fn item(project: &Project, shown: &Shown, names: &Names, line: &Line, notes: &HashMap<ItemId, String>) -> Option<Item> {
    let effect = shown.effect;
    let id = item_of(line.row);
    let near = match id {
        Some(_) => None,
        None => {
            let owner = ItemId::from(line.row & ITEM);
            let own = effect.node(owner).and_then(|node| node.states);
            own.as_ref().unwrap_or(&shown.states).first().map(|state| state.id)
        }
    };
    let mut item = Item {
        item: id,
        near,
        kind: line.kind,
        name: match id {
            Some(id) => names.item(effect, id)?,
            None => names.with("FX_EffectTree_States", &[&line.count.to_string()]),
        },
        index: line.index,
        count: line.count,
        is_editable: false,
        is_hidden: false,
        note: String::new(),
        proxy: None,
        is_level: false,
        is_fixed: false,
        is_previewed: line.kind == Kind::State && line.index == shown.state,
        states: None,
        action_type: None,
        slot: None,
    };
    let Some(id) = id else { return Some(item) };
    let parent = effect.place(id).and_then(|place| place.parent);
    match line.kind {
        Kind::Node => {
            let node = effect.node(id)?;
            let above = parent.and_then(|parent| effect.node(parent));
            item.is_editable = parent.is_some() && matches!(**effect, FxEffect::Fxr(_));
            item.is_hidden = shown.tree.hidden.contains(&(shown.entry.id(), id));
            item.is_level = above.as_ref().is_some_and(|above| above.kind == FxNodeKind::LevelsOfDetail);
            item.note = notes.get(&id).cloned().unwrap_or_default();
            if let (FxEffect::Fxr(fxr), Some(target)) = (&**effect, node.target_effect.filter(|_| parent.is_some())) {
                let exists = project.parts.get::<FxBank>().is_ok_and(|bank| bank.get(target).is_some());
                item.proxy = Some(Proxy {
                    id: target,
                    name: effect_name(target),
                    can_open: exists && target != shown.entry.effect_id(),
                    refusal: inline_refusal(parent.and_then(|parent| fxr.node(parent))).map(str::to_owned),
                });
            }
        }
        Kind::Config => item.states = states_of(effect, id, line.index, shown.states.len()),
        Kind::Action => {
            let action = effect.action(id)?;
            item.action_type = matches!(**effect, FxEffect::Fxr(_)).then_some(action.type_id);
            item.slot = action.slot;
        }
        Kind::Call => {
            let is_list = |parent| match &**effect {
                FxEffect::Fxr(_) => false,
                FxEffect::Dlse(effect) => effect.is_call_list(parent),
                FxEffect::Fxr1(effect) => effect.is_call_list(parent),
            };
            item.is_fixed = !parent.is_some_and(is_list);
        }
        Kind::States | Kind::State | Kind::Exit => {}
    }
    Some(item)
}

/// The states that use a config. One that the map doesn't have uses what the first does.
fn states_of(effect: &FxEffect, config: ItemId, index: usize, states: usize) -> Option<Vec<usize>> {
    let node = effect.node(effect.place(config)?.parent?)?;
    let map = node.state_config_map?;
    let first = map.first().copied().unwrap_or(0);
    let uses = |state: &usize| map.get(*state).copied().unwrap_or(first) == index as i32;
    Some((0..states.max(map.len())).filter(uses).collect())
}

/// What the tree shows, beside its rows.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxTreeInfo")]
struct Info {
    doc: DocId,
    /// Whether it is one of the games up to Bloodborne, whose effects have no nodes to edit.
    is_older: bool,
    states: usize,
    /// How many whole effects it is made of, and which is shown. 0 for an effect that is just one.
    variants: usize,
    variant: usize,
    /// Whether a new effect can be made of a node: that goes into the binders of this one.
    can_extract: bool,
    /// The row of the selected part, and the part itself.
    row: Option<u32>,
    selected: Option<Item>,
}

fn info(project: &Project, view: u32) -> Result<Option<Info>> {
    let Some(shown) = shown(project, view)? else { return Ok(None) };
    let selected = project.parts.get::<FxViews>()?.get(view)?.item();
    let lines = Walk::of(&shown, false);
    let line = selected.and_then(|item| lines.iter().find(|line| item_of(line.row) == Some(item)));
    let notes = notes_of(project, &shown);
    let names = Names(text_of(project));
    Ok(Some(Info {
        doc: shown.entry.id(),
        is_older: !matches!(**shown.effect, FxEffect::Fxr(_)),
        states: shown.states.len(),
        variants: shown.effect.variants().len(),
        variant: shown.variant,
        can_extract: !shown.entry.binders().is_empty(),
        row: line.map(|line| line.row),
        selected: line.and_then(|line| item(project, &shown, &names, line, &notes)),
    }))
}

fn notes_of(project: &Project, shown: &Shown) -> HashMap<ItemId, String> {
    match &**shown.effect {
        FxEffect::Fxr(effect) => known_notes(project, shown.entry.id(), effect),
        _ => HashMap::new(),
    }
}

// ---- The list ----

/// Cells: the label; `1` for a node that playback leaves out, also because of one above it; `1` for what a search found; what is
/// wrong with the node, by lines; its note; and what the menu has to know as JSON (`FxTreeItem`).
struct Tree;

/// How much of a note is in the label.
const NOTE: usize = 40;

fn label(names: &Names, shown: &Shown, item: &Item, info: Option<&NodeInfo>, with_summary: bool) -> String {
    let mut label = item.name.clone();
    match item.kind {
        Kind::State => {
            if item.index == 0 {
                label = format!("{label} {}", names.get("FX_EffectTree_State_Start"));
            }
            if item.is_previewed {
                label = format!("{label} {}", names.get("FX_EffectTree_State_Previewed"));
            }
        }
        Kind::Config => {
            if let Some(states) = &item.states {
                let states: Vec<_> = states.iter().map(ToString::to_string).collect();
                let more = match states.is_empty() {
                    true => names.get("FX_EffectTree_Config_Unused"),
                    false => names.with("FX_EffectTree_Config_States", &[&states.join(", ")]),
                };
                label = format!("{label} {more}");
            }
        }
        Kind::Node => {
            let node = item.item.and_then(|id| shown.effect.node(id));
            let children = node.as_ref().map_or(0, |node| node.children.len());
            if children > 0 {
                label = format!("{label} ({children})");
            }
            let is_proxy = node.is_some_and(|node| node.kind == FxNodeKind::Proxy);
            match info.and_then(|info| info.summary.as_ref()) {
                Some(summary) if is_proxy => label = format!("{label} → {summary}"),
                Some(summary) if with_summary => label = format!("{label}: {summary}"),
                _ => {}
            }
            if !item.note.is_empty() {
                let line = item.note.lines().next().unwrap_or_default();
                let cut: String = line.chars().take(NOTE).collect();
                let more = if cut.len() < line.len() { "…" } else { "" };
                label = format!("{label}  · {cut}{more}");
            }
        }
        _ => {}
    }
    label
}

impl ListSource for Tree {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args = Args::of(args)?;
        let Some(shown) = shown(project, args.view)? else {
            return Ok(ListContent { rows: Vec::new(), docs: Vec::new() });
        };
        let rows = lines(project, &shown, &args).0.iter().map(|line| line.row).collect();
        Ok(ListContent { rows, docs: vec![shown.entry.id()] })
    }

    fn rows(&self, project: &Project, args: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let args = Args::of(args)?;
        let Some(shown) = shown(project, args.view)? else {
            return Ok(rows.iter().map(|row| ListRow::gone(*row)).collect());
        };
        let (lines, found) = lines(project, &shown, &args);
        let by_row: HashMap<_, _> = lines.iter().map(|line| (line.row, line)).collect();
        let selected = project.parts.get::<FxViews>()?.get(args.view)?.item();
        let (names, infos, notes) = (Names(text_of(project)), infos(project, &shown), notes_of(project, &shown));
        let settings = project.shared.get::<Settings>();
        let settings = &settings.fx_editor;
        let flag = |is_it: bool| if is_it { "1" } else { "" }.to_owned();
        let row = |row: &u32| -> Result<ListRow> {
            let Some(line) = by_row.get(row) else { return Ok(ListRow::gone(*row)) };
            let Some(item) = item(project, &shown, &names, line, &notes) else { return Ok(ListRow::gone(*row)) };
            let info = item.item.and_then(|id| infos.get(&id));
            let problems =
                info.filter(|_| settings.FxEditor_EffectTree_Show_Checks).map(|info| info.problems.join("\n"));
            let cells = vec![
                label(&names, &shown, &item, info, settings.FxEditor_EffectTree_Show_Summaries),
                flag(line.is_under_hidden || item.is_hidden),
                flag(found.contains(row)),
                problems.unwrap_or_default(),
                item.note.clone(),
                serde_json::to_string(&item)?,
            ];
            let is_selected = item.item.is_some() && item.item == selected;
            Ok(ListRow {
                depth: line.depth,
                open: line.open,
                heading: line.kind == Kind::States,
                selected: is_selected,
                active: is_selected,
                ..ListRow::new(*row, cells)
            })
        };
        rows.iter().map(row).collect()
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let view = Args::of(args)?.view;
        match selection.active.or_else(|| selection.ids.first().copied()).and_then(item_of) {
            Some(item) => FxViews::select_item(project, view, Some(item)),
            None => Ok(()),
        }
    }
}

impl Args {
    fn of(args: &Json) -> Result<Self> {
        Self::deserialize(args).map_err(|error| AppError::invalid(error.to_string()))
    }
}
