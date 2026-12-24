use std::sync::Arc;

use super::symbols::{int, is_state_machine, Behavior, Symbols};
use crate::doc_model::{HavokDoc, HavokMeta, IndexRole, Place};

/// How a field names an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EventUseKind {
    /// A transition out of a state.
    Transition,
    /// A transition from any state of the state machine.
    Wildcard,
    /// One of the events of a state machine itself, such as the one to return to the state before.
    StateMachine,
    /// One that is sent or waited for.
    Notify,
}

/// A field that names an event (`HavokEventUse` in `HavokBehaviorSymbols_Events.cs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventUse {
    pub owner: Place,
    /// Its index in the fields of the owner's type.
    pub field: usize,
    pub kind: EventUseKind,
    pub machine: Option<Place>,
    /// The state that a transition is from.
    pub from: Option<Place>,
    /// The id of the state that a transition is to, or -1.
    pub to: i32,
}

impl EventUse {
    pub fn is_transition(&self) -> bool {
        matches!(self.kind, EventUseKind::Transition | EventUseKind::Wildcard)
    }
}

impl Symbols {
    /// [`Behavior::event_uses`] of an open file, which are kept until it changes.
    pub fn event_uses(doc: &HavokDoc, meta: &HavokMeta) -> Arc<Vec<Vec<EventUse>>> {
        doc.by_changes(|document| {
            let symbols = Self::of(doc);
            symbols.map(|symbols| Behavior::new(document, &symbols).event_uses(meta)).unwrap_or_default()
        })
    }
}

impl Behavior<'_> {
    /// For each event the fields that name it, by the descriptions of the classes. Fields that name none, or one that isn't
    /// there, are left out.
    pub fn event_uses(&self, meta: &HavokMeta) -> Vec<Vec<EventUse>> {
        let count = self.names(IndexRole::Event).map_or(0, |names| names.len());
        let mut uses = vec![Vec::new(); count];
        if count == 0 {
            return uses;
        }
        for owner in self.symbols.objects() {
            let Some(record) = self.record(owner) else { continue };
            for (field, role) in &*meta.index_fields(self.document.profile.sdk, record.ty()) {
                if *role != IndexRole::Event {
                    continue;
                }
                let index = int(record, &record.ty().fields()[*field].name);
                if let Some(uses) = index.and_then(|index| uses.get_mut(usize::try_from(index).ok()?)) {
                    uses.push(self.event_use(owner, *field));
                }
            }
        }
        uses
    }

    fn event_use(&self, owner: &Place, field: usize) -> EventUse {
        let of = |kind, machine, from, to| EventUse { owner: owner.clone(), field, kind, machine, from, to };
        let machine = || self.owning_state_machine(owner);
        let Some(record) = self.record(owner) else { return of(EventUseKind::Notify, None, None, -1) };
        if is_state_machine(record) {
            return of(EventUseKind::StateMachine, Some(owner.clone()), None, -1);
        }
        if &*record.ty().fields()[field].name != "eventId" || record.get("toStateId").is_none() {
            return of(EventUseKind::Notify, machine(), None, -1);
        }
        // Its list belongs to a state, or to a state machine
        let to = int(record, "toStateId").unwrap_or(-1);
        for array in self.symbols.parents(owner) {
            for holder in self.symbols.parents(array) {
                let Some(record) = self.record(holder) else { continue };
                let has = |field: &str| holder.target_in(self.document, field).as_ref() == Some(array);
                if is_state_machine(record) && has("wildcardTransitions") {
                    return of(EventUseKind::Wildcard, Some(holder.clone()), None, to);
                }
                if has("transitions") && record.get("stateId").is_some() {
                    return of(EventUseKind::Transition, self.owning_state_machine(holder), Some(holder.clone()), to);
                }
            }
        }
        of(EventUseKind::Transition, machine(), None, to)
    }

    /// `Machine › From → To` for a transition, with a star for any state, or else `Machine · object.field`.
    pub fn describe_event_use(&self, event: &EventUse) -> String {
        // C# only has the question mark when there is no text at all
        let name = |place: &Place| {
            let record = self.record(place);
            record.and_then(|record| record.str("name").ok().flatten()).unwrap_or("?").to_owned()
        };
        let machine = event.machine.as_ref().map_or_else(|| "?".to_owned(), name);
        if event.is_transition() {
            let to = event.machine.as_ref().and_then(|machine| self.state_name(machine, event.to));
            let to = to.map_or_else(|| format!("#{}", event.to), str::to_owned);
            let from = event.from.as_ref().map_or_else(|| "*".to_owned(), name);
            return format!("{machine} › {from} → {to}");
        }
        let field = self.record(&event.owner).map_or("", |record| &*record.ty().fields()[event.field].name);
        format!("{machine} · {}.m_{field}", self.label(&event.owner))
    }
}
