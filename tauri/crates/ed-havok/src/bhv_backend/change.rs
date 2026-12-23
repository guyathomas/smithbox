use std::ops::Range;
use std::sync::Arc;

use sb_contract::{Action, ChangedIds, Changes, Description, DocId, Project, Result, Reveal};
use sb_scripts::bhv::{v12, Bhv, Condition, State, Transition};
use sb_settings::Localization;

use super::edit::{gone, moved_to, next_state_id, BhvEdit, BhvValue};
use super::file::{count_in_state, BhvFile, Ids, ParentIds, StateIds};
use super::layout::body_animation_slots;
use super::records::{data, data_mut, BhvPlace, BhvRecordKind};
use super::remap::{count_state_refs, RefChange, Remap, Renumber};
use super::{BhvBank, BhvSelection, EDITOR, HISTORY};

/// Makes a [`BhvEdit`] (`BhvValueChange.cs`, `BhvBytesChange.cs`, `BhvStructureChange.cs`).
///
/// When its file is shown, what it made, moved or left in the place of what it deleted is selected after it and after a redo. An
/// undo only keeps the selection inside of the lists.
pub struct BhvChange {
    doc: DocId,
    edit: BhvEdit,
    is_selecting: bool,
    /// What it comes down to, which is found out when it is done for the first time.
    plan: Option<Plan>,
    description: Description,
}

struct Plan {
    steps: Vec<Step>,
    ids: ChangedIds,
    /// What to select when it was done.
    made: Option<u32>,
}

impl BhvChange {
    /// `None` when it would change nothing, so that there is no step to undo. An error says why it can't be done.
    pub fn new(project: &Project, edit: BhvEdit) -> Result<Option<Self>> {
        let (file, place) = project.parts.get::<BhvBank>()?.find(edit.object()).ok_or_else(gone)?;
        let words = project.shared.get::<Localization>();
        if !edit.check(file, place, &words)? {
            return Ok(None);
        }
        let description = edit.describe(file.bhv(), place, &words);
        Ok(Some(Self { doc: file.id, edit, is_selecting: true, plan: None, description }))
    }

    /// How the history calls it, instead of the name of the menu item or the field.
    #[must_use]
    pub fn described(self, description: Description) -> Self {
        Self { description, ..self }
    }

    /// Leaves the selection where it is, for an edit that doesn't come from the windows of the editor.
    #[must_use]
    pub fn without_selecting(self) -> Self {
        Self { is_selecting: false, ..self }
    }

    fn first(&mut self, project: &mut Project) -> Result<Changes> {
        let bank = project.parts.get::<BhvBank>()?;
        let file = bank.file(self.doc)?;
        let place = file.place(self.edit.object()).ok_or_else(gone)?;
        let mut ids = project.ids(new_objects(&self.edit, file, place)?);
        let new = ids.clone();
        let mut plan = Plan::new(&self.edit, file, place, &mut ids)?;
        let log = match (&self.edit, place) {
            (BhvEdit::Delete { .. }, BhvPlace::State { state }) => {
                let (transitions, slots) = count_state_refs(file.bhv(), state);
                let words = project.shared.get::<Localization>();
                Some(words.format("BHV_Delete_State_Log", &[&state, &file.name(), &transitions, &slots]))
            }
            _ => None,
        };

        let bank = project.parts.get_mut::<BhvBank>()?;
        run(&mut plan.steps, bank.file_mut(self.doc)?, false)?;
        bank.blocks.insert(new, self.doc);
        if let Some(log) = log {
            tracing::info!("{log}");
        }
        let changes = plan.changes(project, self.doc, self.is_selecting);
        self.plan = Some(plan);
        Ok(changes)
    }

    fn again(&mut self, project: &mut Project, backwards: bool) -> Result<Changes> {
        let Some(plan) = &mut self.plan else { return Err(gone()) };
        run(&mut plan.steps, project.parts.get_mut::<BhvBank>()?.file_mut(self.doc)?, backwards)?;
        Ok(plan.changes(project, self.doc, self.is_selecting && !backwards))
    }
}

impl Action for BhvChange {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        match self.plan {
            None => self.first(project),
            Some(_) => self.again(project, false),
        }
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.again(project, true)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}

/// How many ids the new objects need.
fn new_objects(edit: &BhvEdit, file: &BhvFile, place: BhvPlace) -> Result<u32> {
    let bhv = file.bhv();
    let count = match (edit, place) {
        (BhvEdit::AddState { .. } | BhvEdit::AddAnimation { .. }, _) => 1,
        (BhvEdit::AddTransition { .. } | BhvEdit::AddCondition { .. }, _) => 1,
        (BhvEdit::Duplicate { .. }, BhvPlace::State { .. }) => place.state(bhv).map_or(0, count_in_state),
        (BhvEdit::Duplicate { .. }, BhvPlace::Transition { .. }) => {
            place.transition(bhv).map_or(0, |transition| 1 + transition.conditions.len())
        }
        (BhvEdit::Duplicate { .. }, _) => 1,
        _ => 0,
    };
    u32::try_from(count).map_err(|error| sb_contract::AppError::internal(error.to_string()))
}

impl Plan {
    fn new(edit: &BhvEdit, file: &BhvFile, place: BhvPlace, free: &mut Range<u32>) -> Result<Self> {
        let object = edit.object();
        let bhv = &**file.bhv();
        let new = free.start;
        let parent = file.object(place.parent()).ok_or_else(gone)?;
        let mut ids = ChangedIds::These(vec![object]);
        let mut made = None;
        let steps = match (edit, place) {
            (BhvEdit::Value { value, to, .. }, _) => vec![Step::Value { object, value: *value, to: *to }],
            (BhvEdit::Field { record, field, to, .. }, _) => {
                vec![Step::Bytes { object, record: *record, offset: field.offset, bytes: field.encode(*to) }]
            }
            (BhvEdit::Bytes { record, offset, bytes, .. }, _) => {
                let mut bytes = bytes.clone();
                let length = data(bhv, *record, place).ok_or_else(gone)?.len();
                bytes.truncate(length.saturating_sub(*offset));
                vec![Step::Bytes { object, record: *record, offset: *offset, bytes }]
            }
            (BhvEdit::Resize { record, length, .. }, _) => {
                let mut data = data(bhv, *record, place).ok_or_else(gone)?.clone();
                data.resize(*length, 0);
                vec![Step::Data { object, record: *record, data }]
            }
            (BhvEdit::Move { by, .. }, _) => {
                let to = moved_to(bhv, place, *by)?.ok_or_else(gone)?;
                ids = ChangedIds::These(vec![object, parent]);
                made = Some(object);
                match place {
                    BhvPlace::Transition { transition, .. } => {
                        vec![Step::MoveTransition { state: parent, from: transition, to }]
                    }
                    BhvPlace::Condition { condition, .. } => {
                        vec![Step::MoveCondition { transition: parent, from: condition, to }]
                    }
                    _ => return Err(gone()),
                }
            }
            (BhvEdit::Delete { .. }, _) => {
                let is_in_state = matches!(place, BhvPlace::Transition { .. } | BhvPlace::Condition { .. });
                made = next_to(file, place).or(is_in_state.then_some(parent));
                // Behind a state or an animation record everything gets another index
                ids = if is_in_state { ChangedIds::These(vec![object, parent]) } else { ChangedIds::All };
                deletion(file, place, parent)?
            }
            (BhvEdit::Duplicate { .. }, _) => {
                ids = ChangedIds::These(vec![new, parent]);
                made = Some(new);
                vec![duplicate(bhv, place, parent, free).ok_or_else(gone)?]
            }
            (BhvEdit::AddState { .. }, _) => {
                let item = new_state(bhv);
                let ids = StateIds::new(&item, free);
                vec![Step::State { at: bhv.states.len(), item: Some((item, ids)) }]
            }
            (BhvEdit::AddAnimation { .. }, _) => {
                let ids = free.next().unwrap_or_default();
                vec![Step::Animation { at: bhv.animations.len(), item: Some((new_animation(bhv), ids)) }]
            }
            (BhvEdit::AddTransition { state, target }, _) => {
                let target = match target {
                    Some(target) => file.place(*target).ok_or_else(gone)?,
                    None => place,
                };
                let BhvPlace::State { state: target } = target else { return Err(gone()) };
                let item = new_transition(bhv, i32::try_from(target).unwrap_or(i32::MAX));
                let ids = ParentIds::of_transition(&item, free);
                let at = place.state(bhv).ok_or_else(gone)?.transitions.len();
                vec![Step::Transition { state: *state, at, item: Some((item, ids)) }]
            }
            (BhvEdit::AddCondition { transition }, _) => {
                let item = (Condition { unk02: 1, ..Condition::default() }, free.next().unwrap_or_default());
                let at = place.transition(bhv).ok_or_else(gone)?.conditions.len();
                vec![Step::Condition { transition: *transition, at, item: Some(item) }]
            }
        };
        if matches!(
            edit,
            BhvEdit::AddState { .. }
                | BhvEdit::AddAnimation { .. }
                | BhvEdit::AddTransition { .. }
                | BhvEdit::AddCondition { .. }
        ) {
            ids = ChangedIds::These(vec![new, object]);
            made = Some(new);
        }
        Ok(Self { steps, ids, made })
    }

    /// What there is to say after the steps ran.
    fn changes(&self, project: &mut Project, doc: DocId, is_selecting: bool) -> Changes {
        BhvSelection::keep(project, doc);
        let is_shown = project.parts.get_or_default::<BhvSelection>().file() == Some(doc);
        let made = self.made.filter(|_| is_selecting && is_shown);
        let reveal = made.map(|object| Reveal { editor: EDITOR, view: HISTORY.view, objects: vec![object] });
        Changes { docs: vec![doc], ids: self.ids.clone(), reveal }
    }
}

/// What gets the place of an object when it goes: the one behind it, or the one before it when it is the last.
fn next_to(file: &BhvFile, place: BhvPlace) -> Option<u32> {
    let sibling = |by: isize| {
        let mut place = place;
        let (BhvPlace::State { state: index }
        | BhvPlace::Transition { transition: index, .. }
        | BhvPlace::Condition { condition: index, .. }
        | BhvPlace::Animation { animation: index }) = &mut place
        else {
            return None;
        };
        *index = index.checked_add_signed(by)?;
        file.object(place)
    };
    sibling(1).or_else(|| sibling(-1))
}

fn deletion(file: &BhvFile, place: BhvPlace, parent: u32) -> Result<Vec<Step>> {
    let bhv = file.bhv();
    let (remap, last) = match place {
        BhvPlace::State { state } => {
            (Remap::of_states(bhv, Renumber::Deleted(state)), Step::State { at: state, item: None })
        }
        BhvPlace::Animation { animation } => {
            (Remap::of_animations(bhv, Renumber::Deleted(animation)), Step::Animation { at: animation, item: None })
        }
        BhvPlace::Transition { transition, .. } => {
            (Remap::default(), Step::Transition { state: parent, at: transition, item: None })
        }
        BhvPlace::Condition { condition, .. } => {
            (Remap::default(), Step::Condition { transition: parent, at: condition, item: None })
        }
        _ => return Err(gone()),
    };
    let object = |place| file.object(place).ok_or_else(gone);
    let refs = remap.changes.into_iter().map(|change| Ok((object(change.place)?, change))).collect::<Result<_>>()?;
    let mut steps = vec![Step::Refs(refs)];
    // From behind, so that the indices of the others stay right
    for place in remap.gone.iter().rev() {
        let BhvPlace::Transition { transition, .. } = *place else { continue };
        steps.push(Step::Transition { state: object(place.parent())?, at: transition, item: None });
    }
    steps.push(last);
    Ok(steps)
}

fn duplicate(bhv: &Bhv, place: BhvPlace, parent: u32, free: &mut Range<u32>) -> Option<Step> {
    Some(match place {
        BhvPlace::State { .. } => {
            let item = State { id: next_state_id(bhv), ..place.state(bhv)?.clone() };
            let ids = StateIds::new(&item, free);
            Step::State { at: bhv.states.len(), item: Some((item, ids)) }
        }
        BhvPlace::Animation { animation } => {
            let item = bhv.animations.get(animation)?.clone();
            Step::Animation { at: bhv.animations.len(), item: Some((item, free.next()?)) }
        }
        BhvPlace::Transition { transition, .. } => {
            let item = place.transition(bhv)?.clone();
            let ids = ParentIds::of_transition(&item, free);
            Step::Transition { state: parent, at: transition + 1, item: Some((item, ids)) }
        }
        BhvPlace::Condition { condition, .. } => {
            let item = (place.condition(bhv)?.clone(), free.next()?);
            Step::Condition { transition: parent, at: condition + 1, item: Some(item) }
        }
        _ => return None,
    })
}

fn new_state(bhv: &Bhv) -> State {
    let mut state = State { id: next_state_id(bhv), ..State::new(bhv.state_size()) };
    for slot in body_animation_slots(bhv) {
        state.body[slot..slot + 2].copy_from_slice(&(-1i16).to_le_bytes());
    }
    state
}

fn new_animation(bhv: &Bhv) -> Vec<u8> {
    let mut record = vec![0; bhv.animation_size()];
    let ids = v12::ANIMATION_EXTRA_IDS..v12::ANIMATION_EXTRA_IDS + 12;
    record[v12::ANIMATION_ID..][..4].fill(0xFF);
    if bhv.version >= 10 {
        record[ids].fill(0xFF);
    }
    record
}

/// With params of the plain type of the version: 3 since version 10, 1 before.
fn new_transition(bhv: &Bhv, target: i32) -> Transition {
    let mut transition = Transition { target_state_index: target, ..Transition::default() };
    if bhv.version < 10 {
        transition.params = vec![0; 0x1C];
        transition.params[1] = 1;
    }
    transition
}

/// A change that changes places with what was there, so that doing it again takes it back.
enum Step {
    Value {
        object: u32,
        value: BhvValue,
        to: i32,
    },
    Bytes {
        object: u32,
        record: BhvRecordKind,
        offset: usize,
        bytes: Vec<u8>,
    },
    /// All raw data of one kind, which can have another length.
    Data {
        object: u32,
        record: BhvRecordKind,
        data: Vec<u8>,
    },
    /// The places in them are those when the change was made.
    Refs(Vec<(u32, RefChange)>),
    /// Puts the state in when it is here, and else takes it out. So do the next three.
    State {
        at: usize,
        item: Option<(State, StateIds)>,
    },
    Animation {
        at: usize,
        item: Option<(Vec<u8>, u32)>,
    },
    Transition {
        state: u32,
        at: usize,
        item: Option<(Transition, ParentIds)>,
    },
    Condition {
        transition: u32,
        at: usize,
        item: Option<(Condition, u32)>,
    },
    MoveTransition {
        state: u32,
        from: usize,
        to: usize,
    },
    MoveCondition {
        transition: u32,
        from: usize,
        to: usize,
    },
}

/// All of the steps, or none when one fails.
fn run(steps: &mut [Step], file: &mut BhvFile, backwards: bool) -> Result<()> {
    let count = steps.len();
    let at = |n: usize| if backwards { count - 1 - n } else { n };
    for n in 0..count {
        if let Err(error) = steps[at(n)].run(file) {
            for n in (0..n).rev() {
                steps[at(n)].run(file)?;
            }
            return Err(error);
        }
    }
    Ok(())
}

impl Step {
    /// An error means that nothing changed.
    fn run(&mut self, file: &mut BhvFile) -> Result<()> {
        let place_of = |file: &BhvFile, object| file.place(object).ok_or_else(gone);
        match self {
            Self::Value { object, value, to } => {
                let place = place_of(file, *object)?;
                *to = value.replace(Arc::make_mut(&mut file.bhv), place, *to).ok_or_else(gone)?;
            }
            Self::Bytes { object, record, offset, bytes } => {
                let place = place_of(file, *object)?;
                let data = data_mut(Arc::make_mut(&mut file.bhv), *record, place).ok_or_else(gone)?;
                let range = *offset..*offset + bytes.len();
                data.get_mut(range).ok_or_else(gone)?.swap_with_slice(bytes);
            }
            Self::Data { object, record, data } => {
                let place = place_of(file, *object)?;
                let old = data_mut(Arc::make_mut(&mut file.bhv), *record, place).ok_or_else(gone)?;
                std::mem::swap(old, data);
            }
            Self::Refs(changes) => {
                let places = file.places();
                for (object, change) in &mut *changes {
                    change.place = *places.get(object).ok_or_else(gone)?;
                }
                let bhv = Arc::make_mut(&mut file.bhv);
                for (_, change) in changes {
                    let old = change.swap(bhv);
                    debug_assert!(old.is_some(), "the places are there");
                }
            }
            Self::State { at, item } => {
                let (bhv, ids) = file.parts_mut();
                toggle(&mut bhv.states, &mut ids.states, *at, item)?;
            }
            Self::Animation { at, item } => {
                let (bhv, ids) = file.parts_mut();
                toggle(&mut bhv.animations, &mut ids.animations, *at, item)?;
            }
            Self::Transition { state, at, item } => {
                let (transitions, ids) = transitions(file, *state)?;
                toggle(transitions, ids, *at, item)?;
            }
            Self::Condition { transition, at, item } => {
                let (conditions, ids) = conditions(file, *transition)?;
                toggle(conditions, ids, *at, item)?;
            }
            Self::MoveTransition { state, from, to } => {
                let (transitions, ids) = transitions(file, *state)?;
                shift(transitions, ids, from, to)?;
            }
            Self::MoveCondition { transition, from, to } => {
                let (conditions, ids) = conditions(file, *transition)?;
                shift(conditions, ids, from, to)?;
            }
        }
        Ok(())
    }
}

impl BhvFile {
    /// What a save or a tool still holds stays as it is.
    fn parts_mut(&mut self) -> (&mut Bhv, &mut Ids) {
        (Arc::make_mut(&mut self.bhv), Arc::make_mut(&mut self.ids))
    }
}

fn transitions(file: &mut BhvFile, state: u32) -> Result<(&mut Vec<Transition>, &mut Vec<ParentIds>)> {
    let index = file.ids.states.iter().position(|ids| ids.id == state).ok_or_else(gone)?;
    let (bhv, ids) = file.parts_mut();
    Ok((&mut bhv.states[index].transitions, &mut ids.states[index].transitions))
}

fn conditions(file: &mut BhvFile, transition: u32) -> Result<(&mut Vec<Condition>, &mut Vec<u32>)> {
    let Some(BhvPlace::Transition { state, transition }) = file.place(transition) else { return Err(gone()) };
    let (bhv, ids) = file.parts_mut();
    let ids = &mut ids.states[state].transitions[transition].children;
    Ok((&mut bhv.states[state].transitions[transition].conditions, ids))
}

fn toggle<T, I>(items: &mut Vec<T>, ids: &mut Vec<I>, at: usize, item: &mut Option<(T, I)>) -> Result<()> {
    match item.take() {
        Some((new, id)) if at <= items.len() => {
            items.insert(at, new);
            ids.insert(at, id);
        }
        None if at < items.len() => *item = Some((items.remove(at), ids.remove(at))),
        kept => {
            *item = kept;
            return Err(gone());
        }
    }
    Ok(())
}

fn shift<T, I>(items: &mut [T], ids: &mut [I], from: &mut usize, to: &mut usize) -> Result<()> {
    let range = (*from).min(*to)..(*from).max(*to) + 1;
    let (items, ids) = (items.get_mut(range.clone()).ok_or_else(gone)?, ids.get_mut(range).ok_or_else(gone)?);
    if from < to {
        items.rotate_left(1);
        ids.rotate_left(1);
    } else {
        items.rotate_right(1);
        ids.rotate_right(1);
    }
    std::mem::swap(from, to);
    Ok(())
}

#[cfg(test)]
mod tests {
    use sb_containers::DcxType;

    use super::super::file::Entry;
    use super::*;

    /// The steps of a real edit are made for the file as it is, so all of them work.
    #[test]
    fn a_step_that_fails_takes_those_before_it_back() {
        let bhv = Bhv { states: vec![State::default(), State::default()], ..Bhv::default() };
        let ids = Ids::new(&bhv, &mut (10..12));
        let entry = Entry { name: "w001.bhv".to_owned(), id: 1, nth: 0, compression: DcxType::None };
        let mut file =
            BhvFile { id: DocId(1), entry, bhv: Arc::new(bhv), ids: Arc::new(ids), saved: Arc::from(Vec::new()) };
        let before = file.clone();
        let mut steps = [
            Step::Value { object: 11, value: BhvValue::StateId, to: 7 },
            Step::State { at: 0, item: None },
            Step::Animation { at: 3, item: None },
        ];
        for _ in 0..2 {
            assert!(run(&mut steps, &mut file, false).is_err());
            assert_eq!((&file.bhv, &file.ids), (&before.bhv, &before.ids));
        }
        run(&mut steps[..2], &mut file, false).unwrap();
        assert_eq!((file.bhv.states[0].id, file.ids.states[0].id, file.bhv.states.len()), (7, 11, 1));
        run(&mut steps[..2], &mut file, true).unwrap();
        assert_eq!((&file.bhv, &file.ids), (&before.bhv, &before.ids));
    }
}
