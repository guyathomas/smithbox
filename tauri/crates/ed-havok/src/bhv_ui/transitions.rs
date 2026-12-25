//! The transitions of the state that is shown, with their conditions, and those that lead to it (`BhvTransitionView.cs`).

use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{AppError, ListRow, ListSource, Project, Registry, Result};
use sb_edit::Edit;
use sb_scripts::bhv::v12;
use sb_settings::Settings;
use serde_json::Value as Json;

use super::meaning::{format_value, FieldsOf};
use super::records::{incoming, read_i32, select_object};
use super::{number, selection, shown, words, BhvViews};
use crate::bhv_backend::labels::state_label;
use crate::bhv_backend::{fields, BhvBank, BhvPlace, BhvRecordKind, BhvSelection};

pub(super) fn register(r: &mut Registry) {
    r.list("bhv/transitions", Arc::new(Transitions));
    r.list("bhv/incoming", Arc::new(Incoming));
    // Shows the state that a transition leads to. Nothing happens when there is none
    r.edit("bhv/follow", |project, transition: u32| {
        let (file, place) = project.parts.get::<BhvBank>()?.find(transition).ok_or_else(super::edits::gone)?;
        let target = place.transition(file.bhv()).ok_or_else(|| AppError::invalid("This is no transition"))?;
        let state = usize::try_from(target.target_state_index).ok();
        match state.and_then(|state| file.object(BhvPlace::State { state })) {
            Some(state) => {
                project.take_back()?;
                BhvSelection::select(project, state)
            }
            None => Ok(()),
        }
    });
}

/// No arguments. Cells: the text, a longer one, `transition` or `condition`, and for the menu which one it is in its list, how many
/// there are, and the id of the state or transition that it is in.
struct Transitions;

impl ListSource for Transitions {
    fn build(&self, project: &Project, _: &Json) -> Result<ListContent> {
        let Some(file) = shown(project)? else { return Ok(ListContent::default()) };
        let docs = vec![file.id];
        let Some(state) = selection(project).state() else { return Ok(ListContent { rows: Vec::new(), docs }) };
        let Some(item) = file.bhv().states.get(state) else { return Ok(ListContent { rows: Vec::new(), docs }) };
        let views = project.parts.get::<BhvViews>()?;
        let settings = project.shared.get::<Settings>();
        let mut order: Vec<_> = (0..item.transitions.len()).collect();
        if settings.behavior_editor.BehaviorEditor_Transitions_Game_Order {
            order.reverse();
        }
        let mut rows = Vec::new();
        for transition in order {
            let Some(row) = file.object(BhvPlace::Transition { state, transition }) else { continue };
            rows.push(row);
            if views.open.contains(&row) {
                let conditions = 0..item.transitions[transition].conditions.len();
                let place = |condition| BhvPlace::Condition { state, transition, condition };
                rows.extend(conditions.filter_map(|condition| file.object(place(condition))));
            }
        }
        Ok(ListContent { rows, docs })
    }

    fn rows(&self, project: &Project, _: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let Some(file) = shown(project)? else { return Ok(rows.iter().copied().map(ListRow::gone).collect()) };
        let bank = project.parts.get::<BhvBank>()?;
        let (bhv, places, views) = (&**file.bhv(), file.places(), project.parts.get::<BhvViews>()?);
        let (words, target) = (words(project), selection(project).target());
        let binder = &bank.binder_of(file.id)?.name;
        let of = FieldsOf { project, words: &words, enums: bank.enums(), bhv, binder, file: file.name() };

        let id_of = |place: BhvPlace| file.object(place).map(|id| id.to_string()).unwrap_or_default();
        let transition_row = |id: u32, state: usize, index: usize| {
            let item = &bhv.states[state].transitions[index];
            let (leads_to, conditions) = (item.target_state_index, item.conditions.len());
            let to = state_label(bhv, leads_to, &words);
            let mut text = words.format("BHV_TransitionView_Transition", &[&index, &to, &conditions]);
            // C# reads it in data of 8 bytes and more, which is the same
            let matrix = read_i32(&item.params, v12::PARAMS_CHANGE_STATE_MATRIX_ID).filter(|_| bhv.version >= 10);
            if let Some(matrix) = matrix.filter(|matrix| *matrix != 0) {
                text += "  ";
                text += &words.format("BHV_TransitionView_Matrix", &[&matrix]);
            }
            let tip = match leads_to == number(state) {
                true => "BHV_TransitionView_Self_TT",
                false => "BHV_TransitionView_Transition_TT",
            };
            let count = bhv.states[state].transitions.len();
            let cells = [
                text,
                words.get(tip).to_owned(),
                "transition".to_owned(),
                index.to_string(),
                count.to_string(),
                id_of(BhvPlace::State { state }),
            ];
            ListRow { open: (conditions > 0).then(|| views.open.contains(&id)), ..ListRow::new(id, cells.into()) }
        };
        let condition_row = |id: u32, place: BhvPlace, index: usize| {
            let Some(parent) = place.transition(bhv) else { return ListRow::gone(id) };
            let text = condition_text(&of, place).unwrap_or_default();
            let count = parent.conditions.len();
            let numbers = [index.to_string(), count.to_string(), id_of(place.parent())];
            let cells = [text, String::new(), "condition".to_owned()].into_iter().chain(numbers).collect();
            ListRow { depth: 1, ..ListRow::new(id, cells) }
        };
        let row = |id: &u32| {
            let Some(place) = places.get(id).copied() else { return ListRow::gone(*id) };
            let row = match place {
                BhvPlace::Transition { state, transition } => transition_row(*id, state, transition),
                BhvPlace::Condition { condition, .. } => condition_row(*id, place, condition),
                _ => ListRow::gone(*id),
            };
            let is_selected = target == Some(place);
            ListRow { selected: is_selected, active: is_selected, ..row }
        };
        Ok(rows.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, _: &Json, selection: ListSelection) -> Result<()> {
        select_object(project, &selection)
    }
}

/// What a condition checks. `None` when there is no such one.
pub(super) fn condition_text(of: &FieldsOf, place: BhvPlace) -> Option<String> {
    let BhvPlace::Condition { condition, .. } = place else { return None };
    let (words, item) = (of.words, place.condition(of.bhv)?);
    let mut text = words.format("BHV_TransitionView_Condition", &[&condition, &item.r#type, &item.data.len()]);
    // The first known field says what it checks
    let field = fields(of.bhv, BhvRecordKind::ConditionData, place).first();
    if let Some((field, value)) = field.and_then(|field| Some((field, field.read(&item.data)?))) {
        text += &format!("  {} = {}", words.get(field.label_key), format_value(field, value));
        if let Some(meaning) = of.meaning(field, value) {
            text += &format!(" ({})", meaning.text());
        }
    }
    if item.unk02 != 0 {
        text += "  ";
        text += words.get("BHV_TransitionView_Optional");
    }
    Some(text)
}

/// No arguments. One cell: the state that a transition is of, and which one of it. A click shows that state.
struct Incoming;

impl ListSource for Incoming {
    fn build(&self, project: &Project, _: &Json) -> Result<ListContent> {
        let Some(file) = shown(project)? else { return Ok(ListContent::default()) };
        let state = selection(project).state();
        let found = state.into_iter().flat_map(|state| incoming(file.bhv(), state));
        let rows = found.filter_map(|(state, transition)| file.object(BhvPlace::Transition { state, transition }));
        Ok(ListContent { rows: rows.collect(), docs: vec![file.id] })
    }

    fn rows(&self, project: &Project, _: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let Some(file) = shown(project)? else { return Ok(rows.iter().copied().map(ListRow::gone).collect()) };
        let (places, words) = (file.places(), words(project));
        let row = |id: &u32| match places.get(id) {
            Some(BhvPlace::Transition { state, transition }) => {
                let from = state_label(file.bhv(), number(*state), &words);
                ListRow::new(*id, vec![format!("{from}  #{transition}")])
            }
            _ => ListRow::gone(*id),
        };
        Ok(rows.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, _: &Json, selection: ListSelection) -> Result<()> {
        let Some(row) = selection.active.or(selection.ids.first().copied()) else { return Ok(()) };
        let (file, place) = project.parts.get::<BhvBank>()?.find(row).ok_or_else(super::edits::gone)?;
        let (doc, state) = (file.id, place.parent());
        project.take_back()?;
        BhvSelection::jump(project, doc, state)
    }
}
