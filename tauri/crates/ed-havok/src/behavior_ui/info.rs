//! What the panels of a view show around their lists.

use std::collections::BTreeMap;

use sb_contract::event::ViewChange;
use sb_contract::{DocId, HistoryId, ProjectType, Registry, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use serde::Serialize;
use ts_rs::TS;

use super::actions::registration;
use super::names::{has_duplicates, row_of};
use super::{index_of, BehaviorContents, OfBehaviorView, Shown};
use crate::bank::{file_name, HavokBank, BEHAVIOR};
use crate::behavior_core::{is_modifier, load_changes, Animations, FileChanges};
use crate::doc_model::{IndexRole, Place};
use crate::editor_ui::{emit, text, HavokViews};

pub(super) fn register(r: &mut Registry) {
    r.query("behavior/view/info", |project, args: OfBehaviorView| {
        Shown::of(project, args.view)?.map(|shown| info(&shown)).transpose()
    });
    r.query("behavior/view/selected", |project, args: OfBehaviorView| {
        let shown = Shown::of(project, args.view)?;
        let shown = shown.filter(|shown| shown.state.contents != BehaviorContents::Objects);
        Ok(shown.and_then(|shown| selected(&shown, shown.state.contents, shown.chosen()?)))
    });
    // The same, or the state that is selected in the graph: what the Properties window shows
    r.query("behavior/view/edited", |project, args: OfBehaviorView| {
        let shown = Shown::of(project, args.view)?;
        let shown = shown.filter(|shown| shown.state.contents != BehaviorContents::Objects);
        Ok(shown.and_then(|shown| {
            let contents = if shown.in_graph().is_some() { BehaviorContents::Outline } else { shown.state.contents };
            selected(&shown, contents, shown.edited()?.1)
        }))
    });
    r.task("behavior/changes/load", |cx, args: OfBehaviorView| {
        let view = HistoryId { editor: BEHAVIOR, view: args.view };
        if let Some(file) = cx.read(|project| Ok(project.parts.get::<HavokViews>()?.get(view)?.file()))? {
            load_changes(&cx, file)?;
            announce(&cx, view)?;
        }
        Ok(())
    });
    r.task("behavior/animations/reload", |cx, args: OfBehaviorView| {
        let view = HistoryId { editor: BEHAVIOR, view: args.view };
        let character = cx.edit(|project| {
            let character = Shown::need(project, args.view)?.character()?;
            Animations::forget(project, &character);
            Ok(character)
        })?;
        announce(&cx, view)?;
        Animations::load(&cx, &character)?;
        announce(&cx, view)
    });
}

fn announce(cx: &TaskContext, view: HistoryId) -> Result<()> {
    cx.edit(|project| {
        emit(project, view, ViewChange::Filter);
        Ok(())
    })
}

/// What a view shows of its behavior. It changes with every `view-changed` of the view, with the document, and when files are saved.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorViewInfo {
    pub doc: DocId,
    pub contents: BehaviorContents,
    /// The table of animations is only there for files with selectors.
    pub has_selectors: bool,
    /// The row of the list that is active, also when a search hides it.
    pub active: Option<u32>,
    /// Goes up when something else than a click selected.
    pub jumps: u32,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub events: usize,
    pub has_duplicate_events: bool,
    /// For a file without events: the name of the file in the same binder that has them, and the link to it.
    pub shared: Option<BehaviorSharedFile>,
    /// The classes of the modifiers, by name.
    pub modifiers: Vec<BehaviorClassCount>,
    pub animations: BehaviorAnimationsInfo,
    /// Whether selectors say if they are for a base pose.
    pub has_base_poses: bool,
    /// Whether the dialog of `behavior/registration` is open.
    pub is_registering: bool,
    /// Set as long as `behavior/changes/load` has something to do for the colours: another number after each edit.
    pub uncompared: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct BehaviorSharedFile {
    pub name: String,
    pub link: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct BehaviorClassCount {
    pub name: String,
    pub count: usize,
}

/// The animations of the character that the behavior is of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorAnimationsInfo {
    pub character: String,
    /// The file for which `havok/properties/load` has to read them.
    pub unread: Option<u32>,
    pub time_acts: usize,
    pub files: usize,
    pub error: Option<String>,
}

impl Shown<'_> {
    fn character(&self) -> Result<String> {
        Ok(self.project.parts.get::<HavokBank>()?.file(self.file)?.0.name.clone())
    }

    pub(super) fn crumb(&self, node: &Place) -> BehaviorCrumb {
        let behavior = self.behavior();
        BehaviorCrumb {
            object: self.id(node),
            name: match behavior.text(node, "name") {
                "" => behavior.outline_tag(node).to_owned(),
                name => name.to_owned(),
            },
            label: behavior.outline_label(node),
        }
    }

    /// The row of the list that is shown.
    fn active(&self) -> Option<u32> {
        if self.state.contents == BehaviorContents::Outline {
            return self.node().map(|(row, _)| row);
        }
        let place = self.chosen()?;
        match self.state.contents.role() {
            Some(role) => row_of(self, role, &place),
            None => Some(self.id(&place)),
        }
    }
}

fn info(shown: &Shown) -> Result<BehaviorViewInfo> {
    let (project, state, behavior) = (shown.project, shown.state, shown.behavior());
    let events = behavior.names(IndexRole::Event).map_or(0, |names| names.len());
    let mut classes = BTreeMap::<_, usize>::new();
    for modifier in &shown.symbols.modifiers {
        *classes.entry(behavior.class_name(modifier)).or_default() += 1;
    }
    let is_compared = match shown.changes()? {
        FileChanges::Unknown | FileChanges::Outdated(_) => false,
        FileChanges::New | FileChanges::Unchanged | FileChanges::Unavailable | FileChanges::Compared(_) => true,
    };
    Ok(BehaviorViewInfo {
        doc: shown.doc.id,
        contents: state.contents,
        has_selectors: !shown.symbols.selectors.is_empty(),
        active: shown.active(),
        jumps: state.jumps,
        can_go_back: state.can_go(shown, false),
        can_go_forward: state.can_go(shown, true),
        events,
        has_duplicate_events: has_duplicates(shown),
        shared: if events == 0 { shared(shown)? } else { None },
        modifiers: classes
            .into_iter()
            .map(|(name, count)| BehaviorClassCount { name: name.to_owned(), count })
            .collect(),
        animations: animations(shown)?,
        has_base_poses: project.parts.get::<ProjectModel>()?.descriptor.project_type == ProjectType::NR,
        is_registering: registration(project, shown.view)?.is_some(),
        uncompared: (!is_compared).then(|| shown.doc.changes() as u32),
    })
}

fn animations(shown: &Shown) -> Result<BehaviorAnimationsInfo> {
    let character = shown.character()?;
    let known = Animations::get(shown.project, &character);
    Ok(BehaviorAnimationsInfo {
        character,
        unread: known.is_none().then_some(shown.file),
        time_acts: known.as_ref().map_or(0, |known| known.time_act_entries()),
        files: known.as_ref().map_or(0, |known| known.files()),
        error: known.and_then(|known| known.error.as_ref().map(ToString::to_string)),
    })
}

/// The file `c9997.hkx` of the binder, which has the events of the characters of Elden Ring and Nightreign.
fn shared(shown: &Shown) -> Result<Option<BehaviorSharedFile>> {
    let (binder, _) = shown.project.parts.get::<HavokBank>()?.file(shown.file)?;
    let is_shared = |name: &str| {
        file_name(name).to_ascii_lowercase().starts_with("c9997") && name.to_ascii_lowercase().contains("behaviors")
    };
    let found = binder.all_files().find(|file| file.uid != shown.file && is_shared(&file.name));
    Ok(found.map(|file| {
        let name = file_name(&file.name).to_owned();
        BehaviorSharedFile { link: format!("{BEHAVIOR}/select/{}/{name}", binder.name), name }
    }))
}

/// What is selected in a behavior: an object, an event or a variable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorSelected {
    pub contents: BehaviorContents,
    /// The id of the object. Null for an event or a variable.
    pub object: Option<u32>,
    pub label: String,
    /// The last of the nodes that lead to the object, and how many are before these.
    pub path: Vec<BehaviorCrumb>,
    pub before: usize,
    /// Where a modifier runs.
    pub held_by: Option<String>,
    /// All that is selected, by the ids that dialogs and actions take.
    pub picked: Vec<u32>,
    /// How many rows `behavior/uses` has.
    pub uses: usize,
    /// The names of all selected events or variables, in the order of the file.
    pub names: Vec<String>,
}

/// A node that leads to an object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct BehaviorCrumb {
    pub object: u32,
    pub name: String,
    pub label: String,
}

/// So many nodes of the path are shown, as in C#.
const CRUMBS: usize = 6;

fn selected(shown: &Shown, contents: BehaviorContents, place: Place) -> Option<BehaviorSelected> {
    let behavior = shown.behavior();
    let mut selected = BehaviorSelected {
        contents,
        object: None,
        label: String::new(),
        path: Vec::new(),
        before: 0,
        held_by: None,
        picked: match contents {
            BehaviorContents::Outline => vec![shown.id(&place)],
            contents => shown.picked(contents).iter().map(|place| shown.id(place)).collect(),
        },
        uses: shown.use_count(),
        names: Vec::new(),
    };
    if let Some(role) = contents.role() {
        let names = behavior.names(role).unwrap_or_default();
        let index = index_of(&place)?;
        selected.label = format!("{index}: {}", names.get(index)?);
        let mut picked: Vec<_> = shown.picked(contents).iter().filter_map(index_of).collect();
        picked.sort_unstable();
        selected.names = picked.into_iter().filter_map(|index| names.get(index)).map(str::to_owned).collect();
        return Some(selected);
    }
    let mut path = behavior.outline_path(&place);
    path.reverse();
    selected.before = path.len().saturating_sub(CRUMBS);
    selected.path = path[selected.before..].iter().map(|node| shown.crumb(node)).collect();
    selected.object = Some(shown.id(&place));
    selected.label = match behavior.is_outline_node(&place) {
        true => behavior.outline_label(&place),
        false => behavior.label(&place),
    };
    selected.held_by = behavior.record(&place).is_some_and(is_modifier).then(|| held_by(shown, &place)).flatten();
    Some(selected)
}

fn held_by(shown: &Shown, modifier: &Place) -> Option<String> {
    let behavior = shown.behavior();
    let holders = behavior.modifier_holders(modifier);
    let holder = holders.generator.or_else(|| holders.lists.into_iter().next())?;
    let node = behavior.outline_node(&holder).map_or_else(|| "-".to_owned(), |node| behavior.outline_label(&node));
    Some(text(shown.project, "HAVOK_Modifiers_Held_By", &[&behavior.outline_label(&holder), &node]))
}
