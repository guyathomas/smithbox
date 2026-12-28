use std::collections::{BTreeMap, BTreeSet};

use sb_contract::Result;
use sb_havok::ObjectId;
use sb_settings::Localization;

use super::deletion::Note;
use super::edit::Operation;
use crate::behavior_core::{Behavior, EventUse, EventUseKind};
use crate::doc_model::{HavokMeta, IndexRole, Place, Step};

/// What deleting events changes, for [`Operation::delete_events`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventDeletion {
    pub events: Vec<DeletedEvent>,
    /// How many events after them get another number.
    pub later: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletedEvent {
    pub event: i32,
    /// The transitions on it, which are deleted.
    pub transitions: Vec<EventUse>,
    /// Other fields that name it, which name none then.
    pub fields: Vec<EventUse>,
}

impl EventDeletion {
    /// One for each event, or for the first of many, and then what happens to those after them.
    pub fn notes(&self, behavior: Behavior, words: &Localization) -> Vec<Note> {
        let events = self.events.iter().map(|event| event.note(behavior, words));
        let mut notes = Note::default().with_some(events, 8, words).notes;
        if self.later > 0 {
            notes.push(words.format("HAVOK_BehaviorActions_Delete_Event_Shift", &[&self.later]).into());
        }
        notes
    }
}

impl DeletedEvent {
    fn note(&self, behavior: Behavior, words: &Localization) -> Note {
        let name = behavior.event_name(self.event).unwrap_or_default();
        let mut notes = Vec::new();
        for (uses, key) in [
            (&self.transitions, "HAVOK_BehaviorActions_Delete_Event_Transitions"),
            (&self.fields, "HAVOK_BehaviorActions_Delete_Event_Fields"),
        ] {
            if !uses.is_empty() {
                let some = uses.iter().map(|event| behavior.describe_event_use(event).into());
                notes.push(Note::from(words.format(key, &[&uses.len()])).with_some(some, 6, words));
            }
        }
        if self.fields.iter().any(|event| event.kind == EventUseKind::StateMachine) {
            notes.push(words.get("HAVOK_BehaviorActions_Delete_Event_Machine_Field").to_owned().into());
        }
        if notes.is_empty() {
            notes.push(words.get("HAVOK_BehaviorActions_Delete_Event_Unused").to_owned().into());
        }
        Note { text: words.format("HAVOK_BehaviorActions_Event", &[&name, &self.event]), notes }
    }
}

/// What deleting a variable changes, for [`Operation::delete_variable`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariableDeletion {
    /// The bindings to it, which are deleted, each with an object that has it.
    pub bindings: Vec<(Place, Place)>,
    /// Other fields that name it, which name none then.
    pub fields: Vec<Place>,
    /// How many variables after it get another number.
    pub later: usize,
}

impl VariableDeletion {
    pub fn notes(&self, behavior: Behavior, words: &Localization) -> Vec<Note> {
        let bindings = self.bindings.iter().map(|(object, binding)| {
            Note::from(format!("{}  .{}", behavior.label(object), behavior.text(binding, "memberPath")))
        });
        let count = words.format("HAVOK_BehaviorActions_Delete_Variable_Bindings", &[&self.bindings.len()]);
        let mut notes = vec![Note::from(count).with_some(bindings, 8, words)];
        for (count, key) in [
            (self.fields.len(), "HAVOK_BehaviorActions_Delete_Variable_Fields"),
            (self.later, "HAVOK_BehaviorActions_Delete_Variable_Shift"),
        ] {
            if count > 0 {
                notes.push(words.format(key, &[&count]).into());
            }
        }
        notes
    }
}

impl Behavior<'_> {
    /// What [`Operation::delete_events`] would do. The uses are those of [`Symbols::event_uses`](crate::behavior_core::Symbols::event_uses).
    pub fn describe_delete_events(&self, uses: &[Vec<EventUse>], events: &[i32]) -> EventDeletion {
        let events: BTreeSet<_> = events.iter().filter_map(|event| usize::try_from(*event).ok()).collect();
        let events: Vec<_> = events.into_iter().filter(|event| *event < uses.len()).collect();
        let later = events.first().map_or(0, |first| uses.len() - first - events.len());
        let events = events.into_iter().map(|event| {
            let (transitions, fields) = uses[event].iter().cloned().partition(EventUse::is_transition);
            DeletedEvent { event: event as i32, transitions, fields }
        });
        EventDeletion { events: events.collect(), later }
    }

    /// What [`Operation::delete_variable`] would do.
    pub fn describe_delete_variable(&self, variable: i32, meta: &HavokMeta) -> VariableDeletion {
        let count = self.names(IndexRole::Variable).map_or(0, |names| names.len());
        let fields = self.variable_fields(meta).filter(|(_, named)| *named == variable);
        VariableDeletion {
            bindings: self.bindings_to(variable, false),
            fields: fields.map(|(field, _)| field).collect(),
            later: usize::try_from(variable).map_or(0, |variable| count.saturating_sub(variable + 1)),
        }
    }

    /// The fields that name a variable, but for those of bindings, with its number.
    fn variable_fields<'a>(&'a self, meta: &'a HavokMeta) -> impl Iterator<Item = (Place, i32)> + 'a {
        let objects = self.symbols.objects().iter().filter(|object| self.class_name(object) != "Binding");
        objects.flat_map(|object| {
            let ty = self.record(object).map(|record| record.ty());
            let fields = ty.map(|ty| (ty, meta.index_fields(self.document.profile.sdk, ty)));
            let fields = fields.into_iter().flat_map(|(ty, fields)| {
                let of_variables = fields.iter().filter(|(_, role)| *role == IndexRole::Variable);
                of_variables.map(|(field, _)| (*field, &*ty.fields()[*field].name)).collect::<Vec<_>>()
            });
            fields.map(|(field, name)| (object.then(Step::Field(field as u16)), self.int(object, name)))
        })
    }
}

impl Operation<'_> {
    /// Deletes a transition of a state or a state machine.
    pub fn delete_transition(&mut self, transition: &Place) -> Result<()> {
        match self.remove_transitions([transition])? {
            0 => Err(self.refuse("HAVOK_BehaviorActions_Error_Not_Referenced", &[])),
            _ => Ok(()),
        }
    }

    /// Removes transitions, and the array that they were in when it is empty: the games' files have none without any. Gives how many
    /// there were.
    fn remove_transitions<'p>(&mut self, transitions: impl IntoIterator<Item = &'p Place>) -> Result<usize> {
        let document = self.behavior.document;
        let mut removed = BTreeMap::new();
        for transition in transitions.into_iter().filter(|transition| transition.exists(document)) {
            let Some((list, Step::Item(_))) = transition.split_last() else { continue };
            let Some((array, Step::Field(field))) = list.split_last() else { continue };
            let is_it = |ty: sb_havok::reflection::Type| &*ty.fields()[usize::from(field)].name == "transitions";
            if array.record(document).is_some_and(|array| is_it(array.ty())) && self.draft.remove_item(transition)? {
                *removed.entry((array, list)).or_insert(0) += 1;
            }
        }
        for (array, list) in removed.keys() {
            if self.draft.len(list)? > 0 {
                continue;
            }
            for holder in self.behavior.symbols.parents(array) {
                for field in ["transitions", "wildcardTransitions"] {
                    if holder.target_in(document, field).as_ref() == Some(array) {
                        self.draft.set_field(holder, field, None::<ObjectId>)?;
                    }
                }
            }
        }
        Ok(removed.values().sum())
    }

    /// Deletes events with the transitions on them. Other fields that name one name none then, and those that name a later one
    /// follow it. Events that aren't there are left out, and it is refused when none is.
    ///
    /// Do it before operations that add objects to the same step: the numbers in those aren't changed, as in C#.
    pub fn delete_events(&mut self, events: &[i32]) -> Result<()> {
        let behavior = self.behavior;
        let names = self.list(&behavior.symbols.string_data, "eventNames");
        let infos = behavior.symbols.graph_data.as_ref().and_then(|data| self.list(data, "eventInfos"));
        let (Some(names), Some(infos)) = (names, infos) else { return Err(self.no_graph_data()) };
        let count = self.draft.len(&names)?.min(self.draft.len(&infos)?);
        let events = events.iter().filter_map(|event| usize::try_from(*event).ok());
        let events: BTreeSet<_> = events.filter(|event| *event < count).collect();
        if events.is_empty() {
            return Err(self.no_graph_data());
        }

        let mut transitions = Vec::new();
        let mut before = 0;
        let uses = behavior.event_uses(&self.context.meta);
        for (event, uses) in uses.iter().enumerate() {
            let is_deleted = events.contains(&event);
            for event_use in uses.iter().filter(|_| is_deleted || before > 0) {
                let field = event_use.owner.then(Step::Field(event_use.field as u16));
                if is_deleted && event_use.is_transition() {
                    transitions.push(&event_use.owner);
                } else {
                    self.draft.set(&field, if is_deleted { -1 } else { (event - before) as i32 })?;
                }
            }
            before += usize::from(is_deleted);
        }
        self.remove_transitions(transitions)?;
        for event in events.iter().rev() {
            self.draft.remove(&names, *event)?;
            self.draft.remove(&infos, *event)?;
        }
        Ok(())
    }

    /// Deletes a variable with its bindings. Other fields that name it name none then, and all that names a later one follows it.
    ///
    /// Do it before operations that add objects to the same step: the numbers in those aren't changed, as in C#.
    pub fn delete_variable(&mut self, variable: i32) -> Result<()> {
        let behavior = self.behavior;
        let lists = self.variable_lists()?;
        let is_there = |list: &Place, index: usize| list.item(index).exists(behavior.document);
        let index = usize::try_from(variable).ok();
        let index =
            index.filter(|index| [&lists.names, &lists.infos, &lists.words].iter().all(|list| is_there(list, *index)));
        let Some(index) = index else { return Err(self.no_graph_data()) };

        for set in &behavior.symbols.binding_sets {
            let mut deleted = Vec::new();
            for binding in behavior.bindings(set).filter(|binding| !behavior.is_character_property(binding)) {
                match behavior.int(&binding, "variableIndex") {
                    bound if bound == variable => deleted.push(binding),
                    bound if bound > variable => self.draft.set_field(&binding, "variableIndex", bound - 1)?,
                    _ => {}
                }
            }
            if !deleted.is_empty() {
                let has_it =
                    |owner: &&Place| owner.target_in(behavior.document, "variableBindingSet").as_ref() == Some(set);
                let owners: Vec<_> = behavior.symbols.parents(set).filter(has_it).cloned().collect();
                self.remove_from_set(set, &deleted, &owners)?;
            }
        }
        for (field, named) in behavior.variable_fields(&self.context.meta).filter(|(_, named)| *named >= variable) {
            self.draft.set(&field, if named == variable { -1 } else { named - 1 })?;
        }
        if let Some(value) = behavior.listed_value(variable) {
            self.delete_listed_value(variable, &value, &lists.words)?;
        }
        for list in [Some(&lists.names), Some(&lists.infos), Some(&lists.words), lists.bounds.as_ref()] {
            if let Some(list) = list.filter(|list| is_there(list, index)) {
                self.draft.remove(list, index)?;
            }
        }
        Ok(())
    }

    /// Deletes the value of a variable from the list that it is in, and corrects the indexes of the variables with a later one.
    pub(super) fn delete_listed_value(&mut self, variable: i32, value: &Place, words: &Place) -> Result<()> {
        let behavior = self.behavior;
        let Some((values, Step::Item(index))) = value.split_last() else { return Ok(()) };
        let list_of = |variable| Some(behavior.variable_type(variable)?.value_list()?.0);
        let others = (0..self.draft.len(words)?).map(|other| other as i32).filter(|other| *other != variable);
        let others = others.filter(|other| list_of(*other) == list_of(variable));
        let others: Vec<_> = others.map(|other| words.item(other as usize)).collect();
        // C# deletes it also when another variable has the same one, which then gets the next value
        if others.iter().any(|word| i64::from(behavior.int(word, "value")) == i64::from(index)) {
            return Ok(());
        }
        for word in &others {
            let later = behavior.int(word, "value");
            if i64::from(later) > i64::from(index) {
                self.draft.set_field(word, "value", later - 1)?;
            }
        }
        self.draft.remove(&values, index as usize)
    }
}
