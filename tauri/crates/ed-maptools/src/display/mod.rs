//! Shared map masks and display group editing. The preview belongs to a view.
//! Changes to MSBs use the normal map history, including condition bits.
mod assign;
mod auto;
mod board;
mod connect;
mod nearby;
mod page;
mod presets;
mod sight;
#[cfg(test)]
mod tests;

use board::Board;
use ed_map::scene::display as fields;
use ed_map::{
    actions::{set_groups, NewGroups},
    session::{select, MapSession, MapViews},
};
use fields::{EditSet, Mode};
use sb_contract::{
    event::{ViewChange, ViewChanged},
    list::SelectMode,
    AppError, DocId, Event, Part, Project, ProjectType, Registry, Result,
};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use ts_rs::TS;

pub fn register(r: &mut Registry) {
    r.query("map/display/page", page::page);
    r.query("map/display/presets", presets::list);
    r.edit("map/display/action", action);
    r.edit("map/display/sync", |p, view: u32| sync(p, view));
    r.task("map/display/auto", assign::assign);
}

#[derive(Default)]
struct Views(HashMap<u32, State>);
impl Part for Views {}

#[derive(Clone, Default)]
struct State {
    instance: u32,
    generation: u32,
    mode: Mode,
    edit: EditSet,
    shown: Vec<u32>,
    from: Option<(u32, Option<u32>)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, TS)]
struct Stamp {
    view: u32,
    instance: u32,
    generation: u32,
    maps: Vec<(DocId, u32)>,
    selection: Vec<u32>,
}

fn game(p: &Project) -> Result<ProjectType> {
    Ok(p.parts.get::<ProjectModel>()?.descriptor.project_type)
}
fn state(p: &Project, view: u32) -> Result<State> {
    let instance = p.parts.get::<MapViews>()?.get(view)?.instance();
    if let Some(state) =
        p.parts.get::<Views>().ok().and_then(|v| v.0.get(&view)).filter(|state| state.instance == instance)
    {
        return Ok(state.clone());
    }
    Ok(State { instance, shown: vec![u32::MAX; fields::width(game(p)?)], ..Default::default() })
}
fn stamp(p: &Project, view: u32, state: &State) -> Result<Stamp> {
    let maps = p
        .parts
        .get::<MapSession>()?
        .maps()
        .iter()
        .filter(|m| m.view() == view)
        .map(|m| (m.id(), p.documents().version(m.id()).unwrap_or_default()))
        .collect();
    let selection = p.parts.get::<MapViews>()?.get(view)?.objects().to_vec();
    Ok(Stamp { view, instance: state.instance, generation: state.generation, maps, selection })
}
fn stale() -> AppError {
    AppError::conflict("The map, view or selection changed. Refresh the display groups and try again.")
}
fn check(p: &Project, expected: &Stamp) -> Result<State> {
    let state = state(p, expected.view)?;
    if stamp(p, expected.view, &state)? != *expected {
        return Err(stale());
    }
    Ok(state)
}
fn apply(p: &mut Project, changes: Vec<NewGroups>) -> Result<bool> {
    if changes.is_empty() {
        return Ok(false);
    }
    let Some(step) = set_groups(p, changes)? else { return Ok(false) };
    step.run(p)?;
    Ok(true)
}

fn sync(p: &Project, view: u32) -> Result<()> {
    let Some(active) = p.parts.get::<Views>().ok().and_then(|v| v.0.get(&view)) else { return Ok(()) };
    if p.parts.get::<MapViews>()?.get(view)?.instance() != active.instance {
        return Ok(());
    }
    let board = Board::read(p, active, stamp(p, view, active)?)?;
    let (mask, _) = connect::resolve(&board, active);
    board.apply(p, active, mask)
}

#[derive(Deserialize, TS)]
struct Request {
    view: u32,
    stamp: Option<Stamp>,
    action: Action,
}

#[derive(Deserialize, TS)]
#[serde(tag = "kind")]
enum Action {
    Loader { mode: Mode },
    Edit { set: EditSet },
    Show { groups: Vec<u32> },
    ShowAll { enabled: bool },
    Members { bit: usize, display: bool },
    Linked,
    Selection { replace: bool },
    ViewFrom { connect: bool },
    ClearScope,
    Copy { column: usize },
    Set { column: usize, bits: Vec<usize>, enabled: bool },
    Preset { previous: Option<presets::List>, op: presets::Operation },
    Suggest { count: usize, agreement: f32, display: bool },
}
#[derive(Serialize, TS)]
struct Outcome {
    changed: bool,
    suggestions: Vec<assign::Neighbour>,
}
fn action(p: &mut Project, args: Request) -> Result<Outcome> {
    let view = args.view;
    let mut current = state(p, view)?;
    let writes = matches!(args.action, Action::Set { .. } | Action::Copy { .. } | Action::Suggest { .. });
    if writes {
        p.take_back()?;
    }
    let now = stamp(p, view, &current)?;
    if args.stamp.as_ref().is_some_and(|s| *s != now) || (writes && args.stamp.is_none()) {
        return Err(stale());
    }
    let board = Board::read(p, &current, now)?;
    let mut changes = Vec::new();
    let mut suggestions = Vec::new();
    let mut members = None;
    let invalid = || AppError::invalid("Invalid group or column for this map");
    match args.action {
        Action::Loader { mode } => {
            if !fields::loader_modes(board.game) && mode != Mode::Stored {
                return Err(invalid());
            }
            current.mode = mode;
        }
        Action::Edit { set } => {
            if !board.sets().contains(&set) {
                return Err(invalid());
            }
            current.edit = set;
        }
        Action::Show { groups } => {
            if groups.len() != board.width {
                return Err(invalid());
            }
            current.shown = groups;
        }
        Action::ShowAll { enabled } => {
            current.from = None;
            current.shown.fill(if enabled { u32::MAX } else { 0 });
        }
        Action::Selection { replace } => {
            let mut owners = board.selected().filter_map(|i| board.render(i)).peekable();
            if owners.peek().is_none() {
                return Err(AppError::refused("Select one or more parts with groups"));
            }
            current.from = None;
            if replace {
                current.shown.fill(0);
            }
            for r in owners {
                connect::union(&mut current.shown, &r.draw);
            }
        }
        Action::Members { bit, display } => {
            if bit >= board.width * 32 {
                return Err(invalid());
            }
            members = Some(board.members(bit, display));
        }
        Action::Linked => {
            members = Some(
                connect::resolve(&board, &current)
                    .1
                    .filter(|s| !s.linked.is_empty())
                    .ok_or_else(|| AppError::refused("No nearby linked collisions"))?
                    .linked,
            );
        }
        Action::ClearScope => current.from = None,
        Action::ViewFrom { connect } => connect::start(&board, &mut current, connect)?,
        Action::Preset { previous, op } => {
            if previous.is_none() && !matches!(op, presets::Operation::Last) {
                return Err(stale());
            }
            if let Some(groups) = presets::update(p, previous.as_ref(), op, &current.shown)? {
                current.shown = groups;
                current.from = None;
            }
        }
        Action::Suggest { count, agreement, display } => {
            suggestions = assign::nearby(&board, count, agreement, display, &mut changes)?;
            if suggestions.is_empty() {
                return Err(AppError::refused("Select a part with groups"));
            }
        }
        Action::Copy { column } | Action::Set { column, .. } => {
            if column > 1 {
                return Err(invalid());
            }
            let set = if board.sets().contains(&current.edit) { current.edit } else { EditSet::Main };
            let mut editable = false;
            for target in board.targets(set) {
                let Some(field) = &target.pair[column] else { continue };
                editable = true;
                let mut groups = field.words.clone();
                if let Action::Set { ref bits, enabled, .. } = args.action {
                    for &bit in bits {
                        let word = groups.get_mut(bit / 32).ok_or_else(invalid)?;
                        if enabled {
                            *word |= 1 << (bit % 32);
                        } else {
                            *word &= !(1 << (bit % 32));
                        }
                    }
                } else {
                    for (i, w) in groups.iter_mut().enumerate() {
                        *w = current.shown.get(i).copied().unwrap_or_default();
                    }
                }
                changes.extend(field.change(target.id, groups));
            }
            if !editable {
                return Err(AppError::refused("No editable groups in this column"));
            }
        }
    }
    if let Some(ids) = members {
        select(p, view, &ids, SelectMode::Replace)?;
    }
    let changed = apply(p, changes)?;
    current.generation = current.generation.wrapping_add(1);
    p.parts.get_or_default::<Views>().0.insert(view, current);
    sync(p, view)?;
    p.emit(Event::ViewChanged(ViewChanged { project: p.id, editor: "map".into(), view, change: ViewChange::Filter }));
    Ok(Outcome { changed, suggestions })
}
