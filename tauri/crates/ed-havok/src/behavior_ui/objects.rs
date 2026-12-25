//! `behavior/objects`: all state machines, selectors, clips or modifiers of a behavior, or its selectors with what the character has
//! for their animations (`HavokStateMachineView.cs`, `HavokAnimationTableView.cs` and those beside them).

use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{ListRow, ListSource, Project, ProjectType, Registry, Result, VanillaStatus};
use sb_core::filter::{Candidate, Filter};
use sb_havok::HavokDocument;
use sb_project::project_model::ProjectModel;
use serde::Deserialize;
use serde_json::Value as Json;

use super::state::pick;
use super::{BehaviorContents, Shown};
use crate::bank::HavokBank;
use crate::behavior_core::{Animations, CharacterAnimations};
use crate::doc_model::{find_all, Place};
use crate::editor_ui::{args, flag, Search};

pub(super) fn register(r: &mut Registry) {
    r.list("behavior/objects", Arc::new(Objects));
}

/// The order of the table of animations.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
enum Sort {
    #[default]
    File,
    Name,
    AnimationID,
    State,
}

/// `{ view, contents, text, exact, class, sort, missing }`: the last three are for modifiers and for animations.
///
/// Cells: the name, a word for what it is, the name that users gave it, and `1` for a modifier that is turned off. Those of the
/// animations: the name, the id of the animation, what tells its category, the state, how many clips there are, how many
/// categories have a time act entry, how many clips have a file, and `1` for a base pose. The two that need the animations of the
/// character are empty as long as these aren't read.
struct Objects;

#[derive(Deserialize)]
struct Args {
    view: u32,
    contents: BehaviorContents,
    #[serde(flatten)]
    search: Search,
    #[serde(default)]
    class: Option<String>,
    #[serde(default)]
    sort: Sort,
    /// Only selectors with a clip that the character has no file for.
    #[serde(default)]
    missing: bool,
}

/// The state machines, selectors and clips, in the order of a search from the root, which isn't that of the symbols.
struct Found([Vec<Place>; 3]);

impl Found {
    fn new(document: &HavokDocument) -> Self {
        let classes = ["hkbStateMachine", "CustomManualSelectorGenerator", "hkbClipGenerator"];
        Self(classes.map(|class| find_all(document, document.root, class)))
    }
}

/// The objects that a list has, each in the order that C# has there.
pub(super) fn members(shown: &Shown, contents: BehaviorContents) -> Vec<Place> {
    let symbols = &shown.symbols;
    let found = |class: usize| shown.doc.by_structure(Found::new).0[class].clone();
    match contents {
        BehaviorContents::StateMachines => found(0),
        BehaviorContents::Selectors => found(1),
        BehaviorContents::Clips => found(2),
        BehaviorContents::Animations => symbols.selectors.clone(),
        BehaviorContents::Modifiers => symbols.modifiers.clone(),
        BehaviorContents::Outline
        | BehaviorContents::Variables
        | BehaviorContents::Events
        | BehaviorContents::Objects => Vec::new(),
    }
}

/// The animations of the character that a behavior is of, once they are read. `None` also when they can't be.
pub(super) fn animations(shown: &Shown) -> Option<Arc<CharacterAnimations>> {
    let (binder, _) = shown.project.parts.get::<HavokBank>().ok()?.file(shown.file).ok()?;
    Animations::get(shown.project, &binder.name).filter(|animations| animations.error.is_none())
}

fn name(shown: &Shown, place: &Place) -> String {
    let behavior = shown.behavior();
    match behavior.text(place, "name") {
        "" => behavior.class_name(place).to_owned(),
        name => name.to_owned(),
    }
}

/// The name that users gave to an object with this name.
fn alias(shown: &Shown, name: &str) -> String {
    let given = |bank: &HavokBank| {
        let (_, entry) = bank.file(shown.file).ok()?;
        bank.names.name(&entry.name, name).map(|name| name.to_string())
    };
    shown.project.parts.get::<HavokBank>().ok().and_then(given).unwrap_or_default()
}

/// The state that a selector is in, as the outline writes it.
fn state_of(shown: &Shown, selector: &Place) -> String {
    let behavior = shown.behavior();
    behavior.owning_state(selector).map(|state| behavior.outline_label(state)).unwrap_or_default()
}

/// How many clips a selector has itself, and how many of these have a file.
fn clips(shown: &Shown, selector: &Place, animations: Option<&CharacterAnimations>) -> (usize, usize) {
    let behavior = shown.behavior();
    let children = selector.targets_in(behavior.document, "generators").into_iter().flatten();
    let clips = children.filter(|child| behavior.class_name(child) == "hkbClipGenerator");
    let has_file = |clip: Place| animations.is_some_and(|known| known.has_file(behavior.text(&clip, "animationName")));
    clips.fold((0, 0), |(count, files), clip| (count + 1, files + usize::from(has_file(clip))))
}

fn sort(shown: &Shown, places: &mut [Place], by: Sort) {
    let id = |place: &Place| shown.behavior().int(place, "animId");
    match by {
        Sort::File => {}
        Sort::Name => places.sort_by_cached_key(|place| name(shown, place).to_uppercase()),
        Sort::AnimationID => places.sort_by_cached_key(id),
        Sort::State => places.sort_by_cached_key(|place| (state_of(shown, place).to_uppercase(), id(place))),
    }
}

impl Args {
    fn has(&self, shown: &Shown, filter: &Filter, place: &Place) -> bool {
        let behavior = shown.behavior();
        if self.class.as_ref().is_some_and(|class| behavior.class_name(place) != class) {
            return false;
        }
        if filter.is_empty() {
            return true;
        }
        let name = name(shown, place);
        let changes = || shown.changes().map_or(VanillaStatus::None, |changes| changes.object(place));
        let candidate = Candidate::new(&name).status(&changes);
        match self.contents {
            BehaviorContents::Animations => {
                let has = |text: String| filter.matches(&Candidate::new(&text));
                filter.matches(&candidate)
                    || has(behavior.int(place, "animId").to_string())
                    || has(state_of(shown, place))
            }
            BehaviorContents::Clips => filter.matches(&candidate.alias(&alias(shown, &name))),
            BehaviorContents::Modifiers => filter.matches(&candidate.alias(behavior.class_name(place))),
            _ => filter.matches(&candidate),
        }
    }
}

impl ListSource for Objects {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let args: Args = args(of)?;
        let Some(shown) = Shown::of(project, args.view)? else { return Ok(ListContent::default()) };
        let mut places = members(&shown, args.contents);
        let filter = args.search.filter();
        places.retain(|place| args.has(&shown, &filter, place));
        if args.contents == BehaviorContents::Animations {
            if args.missing {
                let animations = animations(&shown);
                places.retain(|place| {
                    let (count, files) = clips(&shown, place, animations.as_deref());
                    files < count
                });
            }
            sort(&shown, &mut places, args.sort);
        }
        Ok(ListContent { rows: places.iter().map(|place| shown.id(place)).collect(), docs: vec![shown.doc.id] })
    }

    fn rows(&self, project: &Project, of: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let args: Args = args(of)?;
        let Some(shown) = Shown::of(project, args.view)? else {
            return Ok(rows.iter().copied().map(ListRow::gone).collect());
        };
        let (behavior, changes) = (shown.behavior(), shown.changes()?);
        let (picked, animations) = (shown.picked(args.contents), animations(&shown));
        let is_nightreign = project.parts.get::<ProjectModel>()?.descriptor.project_type == ProjectType::NR;
        let row = |id: &u32| {
            let Some(place) = shown.place(*id) else { return ListRow::gone(*id) };
            let name = name(&shown, &place);
            let cells = if args.contents == BehaviorContents::Animations {
                let (count, files) = clips(&shown, &place, animations.as_deref());
                let animation = behavior.int(&place, "animId");
                let categories = animations.as_ref().map(|known| known.categories(i64::from(animation)).len());
                let is_pose = || behavior.record(&place).and_then(|record| record.bool("isBasePoseAnim").ok());
                vec![
                    name,
                    animation.to_string(),
                    behavior.offset_type(&place),
                    state_of(&shown, &place),
                    count.to_string(),
                    categories.map(|count| count.to_string()).unwrap_or_default(),
                    animations.as_ref().map(|_| files.to_string()).unwrap_or_default(),
                    flag(is_nightreign && is_pose() == Some(true)),
                ]
            } else {
                let is_off =
                    args.contents == BehaviorContents::Modifiers && behavior.is_modifier_enabled(&place) == Some(false);
                let alias = if args.contents == BehaviorContents::Clips { alias(&shown, &name) } else { String::new() };
                vec![name, behavior.outline_tag(&place).to_owned(), alias, flag(is_off)]
            };
            ListRow {
                vanilla: changes.object(&place),
                selected: picked.contains(&place),
                active: picked.last() == Some(&place),
                ..ListRow::new(*id, cells)
            }
        };
        Ok(rows.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let Args { view, contents, .. } = args(of)?;
        pick(project, view, contents, &selection, |shown, id| shown.place(id))
    }
}
