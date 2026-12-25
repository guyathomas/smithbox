//! Events and variables: adding, copying and deleting them, and binding a field to a variable.

use sb_contract::props::Choice;
use sb_contract::{AppError, Result};
use sb_settings::Localization;

use super::super::{text, BehaviorContents, Shown};
use super::forms::{Page, Values};
use super::Made;
use crate::behavior_ops::{BehaviorEdit, BindableMember, VariableType};
use crate::doc_model::{HavokMeta, IndexRole, Place};
use crate::scripts::naming;

impl Shown<'_> {
    fn count(&self, role: IndexRole) -> usize {
        self.behavior().names(role).map_or(0, |names| names.len())
    }

    /// `memberPath <- variable`, or the character property that it reads.
    pub(super) fn binding_label(&self, binding: &Place) -> String {
        let behavior = self.behavior();
        let (role, key) = match behavior.is_character_property(binding) {
            true => (IndexRole::CharacterProperty, "HAVOK_BehaviorActions_Binding_Label_Character_Property"),
            false => (IndexRole::Variable, "HAVOK_BehaviorActions_Binding_Label"),
        };
        let index = behavior.int(binding, "variableIndex");
        let name = behavior.names(role).and_then(|names| names.get(index));
        let name = name.map_or_else(|| format!("#{index}"), str::to_owned);
        text(self.project, key, &[behavior.text(binding, "memberPath"), &name])
    }
}

/// Which variable a dialog is about.
fn variable(page: &mut Page, index: i32) {
    let behavior = page.shown.behavior();
    let ty = behavior.variable_type(index).map(|ty| ty.to_string()).unwrap_or_default();
    let name = behavior.variable_name(index).unwrap_or_default();
    page.plain("HAVOK_BehaviorActions_Variable", &[name, &index.to_string(), &ty]);
}

pub(super) fn add(page: &mut Page, values: &Values) {
    page.text(values, "name", "HAVOK_BehaviorActions_Variable_Name_Hint", "");
    let ty = type_of(values);
    let options = VariableType::ALL.iter().map(|ty| Choice { value: ty.to_string(), label: ty.to_string() });
    page.choice("type", "HAVOK_BehaviorActions_Variable_Type", ty.to_string(), options.collect());
    if !ty.is_word() {
        return page.muted("HAVOK_BehaviorActions_Variable_Not_Word", &[]);
    }
    let label = "HAVOK_BehaviorActions_Variable_Initial";
    if ty == VariableType::Real {
        page.float(values, "initial", label);
    } else {
        page.number(values, "initial", label, 0, WORDS);
    }
    page.tip_of("HAVOK_BehaviorActions_Variable_Initial_TT");
}

const WORDS: (i64, i64) = (i32::MIN as i64, i32::MAX as i64);

fn type_of(values: &Values) -> VariableType {
    let chosen = values.text("type", "");
    VariableType::ALL.into_iter().find(|ty| ty.to_string() == chosen).unwrap_or(VariableType::Bool)
}

pub(super) fn apply_add(shown: &Shown, edit: &mut BehaviorEdit, values: &Values) -> Result<Made> {
    let ty = type_of(values);
    let initial = match ty {
        VariableType::Real => values.float(shown, "initial")?,
        ty if ty.is_word() => values.number(shown, "initial", 0, WORDS)? as f64,
        _ => 0.0,
    };
    edit.run(|op| op.add_variable(&values.text("name", ""), ty, initial)).map(Made::Variable)
}

pub(super) fn copy_name(shown: &Shown, values: &Values, index: i32) -> String {
    values.text("name", &format!("{}_Copy", shown.behavior().variable_name(index).unwrap_or_default()))
}

pub(super) fn duplicate(page: &mut Page, values: &Values, index: i32) {
    variable(page, index);
    page.text(values, "name", "HAVOK_BehaviorActions_Variable_Name_Hint", &copy_name(page.shown, values, index));
    let count = page.shown.count(IndexRole::Variable).to_string();
    page.muted("HAVOK_BehaviorActions_Duplicate_Variable_Note", &[&count]);
}

pub(super) fn delete(page: &mut Page, index: i32) {
    let (shown, behavior) = (page.shown, page.shown.behavior());
    page.form.is_deletion = true;
    variable(page, index);
    let shared = &shown.project.shared;
    let deletion = behavior.describe_delete_variable(index, &HavokMeta::of(shared));
    page.notes(deletion.notes(behavior, &shared.get::<Localization>()));
    page.warning("HAVOK_BehaviorActions_Delete_Variable_Warning", &[]);
}

pub(super) fn add_event(page: &mut Page, values: &Values) {
    page.text(values, "name", "HAVOK_BehaviorActions_Event_Name", "");
    let count = page.shown.count(IndexRole::Event).to_string();
    page.muted("HAVOK_BehaviorActions_Add_Event_Note", &[&count]);
}

/// Of so many events the scripts are named.
const MOST: usize = 8;

pub(super) fn delete_events(page: &mut Page, events: &[i32]) {
    let (shown, behavior) = (page.shown, page.shown.behavior());
    page.form.is_deletion = true;
    if events.len() > 1 {
        let title = page.words("HAVOK_BehaviorActions_Delete_Events", &[&events.len().to_string()]);
        page.form.title = title.trim_end_matches('.').to_owned();
    }
    let deletion = behavior.describe_delete_events(&shown.event_uses(), events);
    page.notes(deletion.notes(behavior, &shown.project.shared.get::<Localization>()));
    let names = events.iter().filter_map(|event| behavior.names(IndexRole::Event)?.get(*event));
    for name in names.take(MOST) {
        for (script, lines) in naming(shown.project, shown.file, name) {
            page.warning("HAVOK_BehaviorActions_Delete_Event_Script", &[&script, &lines.to_string()]);
        }
    }
    page.warning("HAVOK_BehaviorActions_Delete_Event_Warning", &[]);
    page.muted("HAVOK_BehaviorActions_Delete_Undo_Note", &[]);
}

/// The fields that can be bound, and the one that is chosen: at first the one that the games bind most, such as the start of a
/// clip.
fn members(shown: &Shown, values: &Values, object: &Place) -> (Vec<BindableMember>, usize) {
    let members: Vec<_> = shown.behavior().bindable_members(object).collect();
    let chosen = values.text("member", "");
    let is_usual = |member: &BindableMember| matches!(member.name, "startTime" | "enableTae");
    let at = members.iter().position(|member| member.name == chosen);
    let at = at.or_else(|| members.iter().position(is_usual)).unwrap_or(0);
    (members, at)
}

pub(super) fn bind(page: &mut Page, values: &Values, object: &Place) {
    let (shown, behavior) = (page.shown, page.shown.behavior());
    page.plain("HAVOK_BehaviorActions_Object", &[&behavior.label(object)]);
    if !behavior.is_bindable(object) {
        return page.blocked("HAVOK_BehaviorActions_Error_Not_Bindable", &[behavior.class_name(object)]);
    }
    let (members, at) = members(shown, values, object);
    let Some(member) = members.get(at) else {
        return page.blocked("HAVOK_BehaviorActions_No_Bindable_Members", &[]);
    };
    let choice = |member: &BindableMember| {
        let bound = behavior.own_binding(object, member).map(|binding| shown.binding_label(&binding));
        let label = format!("{} ({})", member.name, member.type_name());
        Choice {
            value: member.name.to_owned(),
            label: bound.map_or(label.clone(), |bound| format!("{label}  {bound}")),
        }
    };
    page.choice("member", "HAVOK_BehaviorActions_Member", member.name.to_owned(), members.iter().map(choice).collect());
    page.tip_of("HAVOK_BehaviorActions_Member_TT");
    let variable = page.name(values, "variable", BehaviorContents::Variables);
    if let Some(ty) = variable.and_then(|variable| behavior.variable_type(variable)) {
        let ty_name = ty.to_string();
        page.muted("HAVOK_BehaviorActions_Variable_Type_Of", &[&ty_name]);
        if !member.suits(ty) {
            page.warning("HAVOK_BehaviorActions_Variable_Type_Mismatch", &[&ty_name, member.type_name()]);
        }
    }
    if behavior.own_binding(object, member).is_some() {
        page.warning("HAVOK_BehaviorActions_Rebind", &[]);
    }
}

pub(super) fn apply_bind(shown: &Shown, edit: &mut BehaviorEdit, values: &Values, object: &Place) -> Result<Made> {
    let (members, at) = members(shown, values, object);
    let member = members
        .get(at)
        .ok_or_else(|| AppError::refused(text(shown.project, "HAVOK_BehaviorActions_No_Bindable_Members", &[])))?;
    edit.run(|op| op.bind_variable(object, member, values.index("variable"))).map(|()| Made::Nothing)
}
