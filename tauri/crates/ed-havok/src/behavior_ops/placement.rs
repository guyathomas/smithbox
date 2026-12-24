use sb_settings::Localization;

use crate::behavior_core::{is_state, Behavior};
use crate::doc_model::Place;

/// How many objects above a generator are looked at.
const MAX_DEPTH: usize = 8;

/// Where a generator is held, for copies and deletions (`HavokPlacement`).
///
/// The chain goes down from the entry of the list, or from the generator of the state, to the object itself, over generators
/// that only hold one other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Placement {
    /// In the list of a selector. That chooses by index, so a copy goes to the end.
    List { selector: Place, chain: Vec<Place> },
    /// In a state of a state machine.
    State { state: Place, machine: Place, chain: Vec<Place> },
    /// Where a copy can't go and nothing can be deleted, with the reason.
    Unsupported { key: &'static str, arguments: Vec<String> },
}

impl Placement {
    pub fn text(&self, behavior: Behavior, words: &Localization) -> String {
        match self {
            Self::List { selector, .. } => {
                words.format("HAVOK_BehaviorActions_Placement_List", &[&behavior.outline_label(selector)])
            }
            Self::State { state, machine, .. } => {
                let (state, machine) = (behavior.outline_label(state), behavior.outline_label(machine));
                words.format("HAVOK_BehaviorActions_Placement_State", &[&state, &machine])
            }
            Self::Unsupported { key, arguments } => {
                let arguments: Vec<_> =
                    arguments.iter().map(|one| one as &dyn sb_settings::localization::Argument).collect();
                words.format(key, &arguments)
            }
        }
    }
}

/// The field of a generator that only holds another one and is rarely shared.
fn wrapped_field(class: &str) -> Option<&'static str> {
    match class {
        "hkbScriptGenerator" => Some("child"),
        "hkbModifierGenerator" => Some("generator"),
        _ => None,
    }
}

impl Behavior<'_> {
    /// Every place that an object is held at, one for each of its parents.
    pub fn placements(&self, object: &Place) -> Vec<Placement> {
        self.symbols.parents(object).map(|parent| self.placement(parent, object)).collect()
    }

    fn placement(&self, parent: &Place, object: &Place) -> Placement {
        let unsupported = |key, arguments| Placement::Unsupported { key, arguments };
        let not_found =
            |parent: &Place| unsupported("HAVOK_BehaviorActions_Placement_Not_Found", vec![self.label(parent)]);
        let (mut parent, mut chain) = (parent, vec![object.clone()]);
        for _ in 0..MAX_DEPTH {
            let Some(field) = self.field_of(parent, &chain[0]) else { return not_found(parent) };
            let class = self.class_name(parent);
            let (field, is_list) = field.split_once(':').map_or((&*field, false), |(list, _)| (list, true));
            let is_selector = ["hkbManualSelectorGenerator", "CustomManualSelectorGenerator"].contains(&class);
            if is_list && is_selector && field == "generators" {
                return Placement::List { selector: parent.clone(), chain };
            }
            if !is_list && self.record(parent).is_some_and(is_state) {
                let mut machines = self.symbols.parents(parent);
                return match machines.find(|machine| self.class_name(machine) == "hkbStateMachine") {
                    Some(machine) => Placement::State { state: parent.clone(), machine: machine.clone(), chain },
                    None => not_found(parent),
                };
            }
            if is_list || wrapped_field(class) != Some(field) {
                let arguments = vec![class.to_owned(), format!("m_{field}")];
                return unsupported("HAVOK_BehaviorActions_Placement_Unsupported", arguments);
            }
            let mut above = self.symbols.parents(parent);
            if above.len() != 1 {
                let arguments = vec![self.label(parent), above.len().to_string()];
                return unsupported("HAVOK_BehaviorActions_Placement_Shared_Wrapper", arguments);
            }
            chain.insert(0, parent.clone());
            parent = above.next().expect("there is one");
        }
        unsupported("HAVOK_BehaviorActions_Placement_Too_Deep", Vec::new())
    }

    /// The generator below a state that isn't one that only holds another, and where it is.
    pub(super) fn played_generator(&self, state: &Place) -> Option<(Place, &'static str)> {
        let mut generator = state.target_in(self.document, "generator")?;
        for _ in 0..MAX_DEPTH {
            let class = self.class_name(&generator);
            let Some(field) = wrapped_field(class) else { return Some((generator, class)) };
            generator = generator.target_in(self.document, field)?;
        }
        let class = self.class_name(&generator);
        Some((generator, class))
    }
}
