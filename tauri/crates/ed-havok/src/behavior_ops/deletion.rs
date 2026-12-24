use std::collections::HashSet;

use sb_contract::{AppError, Result};
use sb_settings::Localization;

use super::edit::Operation;
use super::placement::Placement;
use crate::behavior_core::Behavior;
use crate::doc_model::{gone, Place};

/// Something to tell the user of an edit before it is done, with what there is to say of it in turn.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Note {
    pub text: String,
    pub notes: Vec<Note>,
}

impl From<String> for Note {
    fn from(text: String) -> Self {
        Self { text, notes: Vec::new() }
    }
}

impl Note {
    /// With the first few of what it is about.
    pub(super) fn with_some(
        self,
        about: impl ExactSizeIterator<Item = Self>,
        most: usize,
        words: &Localization,
    ) -> Self {
        let left = about.len().saturating_sub(most);
        let more = (left > 0).then(|| words.format("HAVOK_BehaviorActions_And_More", &[&left]).into());
        Self { notes: about.take(most).chain(more).collect(), ..self }
    }
}

/// What deleting generators takes out of the file (`DescribeDeleteGenerators`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratorDeletion {
    pub places: Vec<DeletedPlace>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeletedPlace {
    /// An entry in the list of a selector, with the number of entries after it, whose indexes change.
    Entry { selector: Place, index: usize, later: usize },
    /// A state that plays one, with the transitions to it.
    State { state: Place, machine: Place, transitions: Vec<Place> },
}

impl GeneratorDeletion {
    pub fn notes(&self, behavior: Behavior, words: &Localization) -> Vec<Note> {
        let label = |place: &Place| behavior.outline_label(place);
        let place = |place: &DeletedPlace| match place {
            DeletedPlace::Entry { selector, index, later: 0 } => {
                words.format("HAVOK_BehaviorActions_Delete_From_List", &[&label(selector), index])
            }
            DeletedPlace::Entry { selector, index, later } => {
                words.format("HAVOK_BehaviorActions_Delete_From_List_Shift", &[&label(selector), index, later])
            }
            DeletedPlace::State { state, machine, transitions } => {
                let arguments = (label(state), label(machine), transitions.len());
                words.format("HAVOK_BehaviorActions_Delete_State", &[&arguments.0, &arguments.1, &arguments.2])
            }
        };
        let mut notes: Vec<Note> = self.places.iter().map(|one| place(one).into()).collect();
        let mut seen = HashSet::new();
        for one in &self.places {
            let DeletedPlace::Entry { selector, index, later } = one else { continue };
            let is_of = |one: &&DeletedPlace| matches!(one, DeletedPlace::Entry { selector: of, .. } if of == selector);
            if seen.insert(selector) && self.places.iter().filter(is_of).count() == index + later + 1 {
                let key = "HAVOK_BehaviorActions_Delete_Leaves_Empty";
                notes.push(words.format(key, &[&label(selector)]).into());
            }
        }
        notes
    }
}

impl Behavior<'_> {
    /// What [`Operation::delete_generators`] would do. Refuses for the same reasons.
    pub fn describe_delete_generators(&self, generators: &[Place], words: &Localization) -> Result<GeneratorDeletion> {
        let mut places = Vec::new();
        // The same place can hold several of them
        let mut add = |place: DeletedPlace| {
            if !places.contains(&place) {
                places.push(place);
            }
        };
        for generator in generators {
            let refuse = |reason: String| AppError::refused(format!("{}: {reason}", self.outline_label(generator)));
            let placements = self.placements(generator);
            if placements.is_empty() {
                return Err(refuse(words.get("HAVOK_BehaviorActions_Error_Not_Referenced").to_owned()));
            }
            if let Some(unsupported) = placements.iter().find(|one| matches!(one, Placement::Unsupported { .. })) {
                return Err(refuse(unsupported.text(*self, words)));
            }
            for placement in placements {
                match placement {
                    Placement::List { selector, chain } => {
                        let entries = selector.targets_in(self.document, "generators");
                        // C# removes only the first when it is there more than once, so that the generator stays in the file
                        let is_it = |(_, entry): &(usize, &Option<Place>)| entry.as_ref() == chain.first();
                        for (index, _) in entries.iter().enumerate().filter(is_it) {
                            let (selector, later) = (selector.clone(), entries.len() - index - 1);
                            add(DeletedPlace::Entry { selector, index, later });
                        }
                    }
                    Placement::State { state, machine, .. } => add(self.describe_delete_state(state, machine, words)?),
                    Placement::Unsupported { .. } => return Err(gone()),
                }
            }
        }
        let states_of = |machine: &Place| {
            let is_of = |one: &&DeletedPlace| matches!(one, DeletedPlace::State { machine: of, .. } if of == machine);
            places.iter().filter(is_of).count()
        };
        for one in &places {
            let DeletedPlace::State { machine, .. } = one else { continue };
            if machine.targets_in(self.document, "states").len() <= states_of(machine) {
                let machine = self.outline_label(machine);
                return Err(AppError::refused(words.format("HAVOK_BehaviorActions_Error_Only_State", &[&machine])));
            }
        }
        Ok(GeneratorDeletion { places })
    }

    fn describe_delete_state(&self, state: Place, machine: Place, words: &Localization) -> Result<DeletedPlace> {
        let label = |place| self.outline_label(place);
        if machine.targets_in(self.document, "states").len() <= 1 {
            let key = "HAVOK_BehaviorActions_Error_Only_State";
            return Err(AppError::refused(words.format(key, &[&label(&state)])));
        }
        let id = self.int(&state, "stateId");
        if self.int(&machine, "startStateId") == id {
            let key = "HAVOK_BehaviorActions_Error_Start_State";
            return Err(AppError::refused(words.format(key, &[&label(&state), &label(&machine)])));
        }
        let from_others = self.states(&machine).filter(|other| *other != state).flat_map(|other| {
            let array = other.target_in(self.document, "transitions");
            array.map(|array| array.targets_in(self.document, "transitions")).unwrap_or_default().into_iter().flatten()
        });
        let to_it = from_others.filter(|transition| self.int(transition, "toStateId") == id);
        let transitions = to_it.chain(self.wildcards_to(&machine, id)).collect();
        Ok(DeletedPlace::State { state, machine, transitions })
    }
}

impl Operation<'_> {
    /// Deletes selectors, state machines, clips and other generators wherever they are held: the entry in the list of a selector, or
    /// the state that plays one, with the transitions to it.
    pub fn delete_generators(&mut self, generators: &[Place]) -> Result<()> {
        let behavior = self.behavior;
        let deletion = behavior.describe_delete_generators(generators, &self.context.words)?;
        for place in deletion.places {
            match place {
                DeletedPlace::Entry { selector, index, .. } => {
                    let entries = self.list(&selector, "generators").ok_or_else(gone)?;
                    self.draft.remove_item(&entries.item(index))?;
                }
                DeletedPlace::State { state, machine, transitions } => {
                    for transition in &transitions {
                        self.draft.remove_item(transition)?;
                    }
                    self.remove_all(&machine, "states", &state)?;
                }
            }
        }
        Ok(())
    }

    /// Takes an object out of a list, however often it is there.
    pub(super) fn remove_all(&mut self, owner: &Place, list: &str, object: &Place) -> Result<()> {
        let entries = self.list(owner, list).ok_or_else(gone)?;
        for (index, entry) in owner.targets_in(self.behavior.document, list).iter().enumerate() {
            if entry.as_ref() == Some(object) {
                self.draft.remove_item(&entries.item(index))?;
            }
        }
        Ok(())
    }
}
