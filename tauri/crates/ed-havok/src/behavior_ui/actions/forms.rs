//! The dialogs, which are made here: a page sends which one it is, and what the user changed in its fields so far, and gets the lines
//! and fields to show. The same is sent to apply it. A field that the user left as it is isn't sent, so that it follows the others.

use std::collections::HashMap;

use sb_contract::props::Choice;
use sb_contract::{AppError, Registry, Result};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::super::{text, BehaviorContents, Shown};
use super::{act, clipboard, generators, states, variables, Made};
use crate::behavior_ops::{BehaviorEdit, Note};
use crate::doc_model::{gone, Place};

pub(super) fn register(r: &mut Registry) {
    r.query("behavior/form", |project, args: BehaviorFormArgs| {
        let shown = Shown::need(project, args.view)?;
        let mut page = Page::new(&shown);
        args.form.describe(&mut page, &args.values)?;
        Ok(page.form)
    });
    r.query("behavior/form/names", |project, args: BehaviorNamesOf| {
        let shown = Shown::need(project, args.view)?;
        let role = args.names.role().ok_or_else(|| AppError::invalid("Only events and variables have names"))?;
        let names = shown.behavior().names(role).unwrap_or_default();
        let choice = |(index, name)| Choice { value: format!("{index}"), label: format!("{index}: {name}") };
        Ok((0..names.len()).zip(names.iter()).map(choice).collect::<Vec<_>>())
    });
    r.task("behavior/form/apply", |cx, args: BehaviorFormArgs| {
        act(&cx, args.view, args.form.title(), |shown, edit| args.form.apply(shown, edit, &args.values))
    });
}

/// A dialog, with what it is about: ids of objects, or of the names of events and variables.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
enum BehaviorForm {
    AddAnimation {
        selector: u32,
    },
    CloneState {
        state: u32,
    },
    /// From a state, or from any when there is none.
    AddTransition {
        machine: Option<u32>,
        from: Option<u32>,
        to: Option<u32>,
    },
    /// Like a state, or like the one that has a selector.
    NewAction {
        object: u32,
    },
    /// A clip, a selector or a state machine.
    Duplicate {
        object: u32,
    },
    Delete {
        objects: Vec<u32>,
    },
    BindVariable {
        object: u32,
    },
    AddVariable,
    DuplicateVariable {
        variable: u32,
    },
    DeleteVariable {
        variable: u32,
    },
    AddEvent,
    DeleteEvents {
        events: Vec<u32>,
    },
    /// What was copied in another file, next to an object or into it.
    Paste {
        target: Option<u32>,
    },
}

#[derive(Debug, Clone, Deserialize, TS)]
struct BehaviorFormArgs {
    view: u32,
    form: BehaviorForm,
    /// What the user changed, by the keys of the fields.
    values: Values,
}

/// All events or all variables, to choose one.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct BehaviorNamesOf {
    view: u32,
    names: BehaviorContents,
}

/// What a dialog shows.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorFormView {
    pub title: String,
    pub items: Vec<BehaviorFormItem>,
    /// Whether it can be done at all.
    pub can_apply: bool,
    /// It takes something out of the file.
    pub is_deletion: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
pub enum BehaviorFormItem {
    Heading {
        text: String,
        tip: String,
    },
    Text {
        text: String,
        tone: BehaviorFormTone,
        tip: Option<String>,
        /// 1 for a point of a list, 2 for one below that.
        depth: u8,
        /// A button that fills in a field.
        offer: Option<BehaviorFormOffer>,
    },
    Field {
        key: String,
        label: String,
        value: String,
        input: BehaviorFormInput,
        tip: Option<String>,
        error: Option<String>,
    },
    Check {
        key: String,
        label: String,
        value: bool,
        tip: Option<String>,
    },
    /// Names to choose any number of.
    Ticks {
        key: String,
        label: String,
        names: Vec<String>,
        ticked: Vec<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub enum BehaviorFormTone {
    Plain,
    Muted,
    Good,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct BehaviorFormOffer {
    pub key: String,
    pub value: String,
    pub label: String,
    pub tip: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
pub enum BehaviorFormInput {
    Text,
    Number,
    Choice {
        options: Vec<Choice>,
    },
    /// The index of an event or a variable. `text` is what it is now, or what to do when there is none.
    Name {
        of: BehaviorContents,
        text: String,
    },
}

/// What the user changed. Each field has one text, but for those with any number of ticks.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, TS)]
#[serde(transparent)]
#[ts(rename = "BehaviorFormValues")]
pub(super) struct Values(HashMap<String, Vec<String>>);

impl Values {
    fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(|texts| texts.first().map(String::as_str).unwrap_or_default())
    }

    /// Without the blanks around it.
    pub fn text(&self, key: &str, default: &str) -> String {
        self.get(key).unwrap_or(default).trim().to_owned()
    }

    pub fn is(&self, key: &str, default: bool) -> bool {
        self.get(key).map_or(default, |value| value == "1")
    }

    /// `None` when it isn't a number.
    fn int(&self, key: &str, default: i64) -> Option<i64> {
        self.get(key).map_or(Some(default), |value| value.trim().parse().ok())
    }

    pub fn index(&self, key: &str) -> i32 {
        self.int(key, -1).and_then(|index| i32::try_from(index).ok()).unwrap_or(-1)
    }

    /// A number between two others, which it is brought into.
    pub fn number(&self, shown: &Shown, key: &str, default: i64, (low, high): (i64, i64)) -> Result<i64> {
        let number = self.int(key, default).ok_or_else(|| AppError::refused(self.not_a_number(shown, key)))?;
        Ok(number.clamp(low, high))
    }

    pub fn float(&self, shown: &Shown, key: &str) -> Result<f64> {
        let value = self.get(key).unwrap_or("0").trim().parse::<f64>().ok().filter(|value| value.is_finite());
        value.ok_or_else(|| AppError::refused(self.not_a_number(shown, key)))
    }

    fn not_a_number(&self, shown: &Shown, key: &str) -> String {
        text(shown.project, "PROPS_Invalid_Number", &[self.get(key).unwrap_or_default()])
    }

    /// Those of `names` that are ticked. At first all are.
    pub fn ticked(&self, key: &str, names: &[String]) -> Vec<String> {
        let is_ticked = |name: &&String| self.0.get(key).is_none_or(|ticked| ticked.contains(name));
        names.iter().filter(is_ticked).cloned().collect()
    }
}

/// A dialog that is being made.
pub(super) struct Page<'a> {
    pub shown: &'a Shown<'a>,
    pub form: BehaviorFormView,
}

impl<'a> Page<'a> {
    fn new(shown: &'a Shown<'a>) -> Self {
        Self { shown, form: BehaviorFormView { can_apply: true, ..BehaviorFormView::default() } }
    }

    pub fn words(&self, key: &str, arguments: &[&str]) -> String {
        text(self.shown.project, key, arguments)
    }

    pub fn heading(&mut self, key: &str, arguments: &[&str]) {
        let item = BehaviorFormItem::Heading {
            text: self.words(key, arguments),
            tip: self.words(&format!("{key}_TT"), arguments),
        };
        self.form.items.push(item);
    }

    pub fn line(&mut self, tone: BehaviorFormTone, text: String) {
        self.form.items.push(BehaviorFormItem::Text { text, tone, tip: None, depth: 0, offer: None });
    }

    pub fn plain(&mut self, key: &str, arguments: &[&str]) {
        self.line(BehaviorFormTone::Plain, self.words(key, arguments));
    }

    pub fn muted(&mut self, key: &str, arguments: &[&str]) {
        self.line(BehaviorFormTone::Muted, self.words(key, arguments));
    }

    pub fn warning(&mut self, key: &str, arguments: &[&str]) {
        self.line(BehaviorFormTone::Warning, self.words(key, arguments));
    }

    /// Why nothing can be done.
    pub fn blocked(&mut self, key: &str, arguments: &[&str]) {
        self.warning(key, arguments);
        self.form.can_apply = false;
    }

    /// A line with a button that fills in a field.
    pub fn offer(&mut self, text: String, offer: BehaviorFormOffer) {
        let tone = BehaviorFormTone::Warning;
        self.form.items.push(BehaviorFormItem::Text { text, tone, tip: None, depth: 0, offer: Some(offer) });
    }

    pub fn notes(&mut self, notes: Vec<Note>) {
        self.notes_at(notes, 1);
    }

    fn notes_at(&mut self, notes: Vec<Note>, depth: u8) {
        for note in notes {
            let tone = if depth > 1 { BehaviorFormTone::Muted } else { BehaviorFormTone::Plain };
            self.form.items.push(BehaviorFormItem::Text { text: note.text, tone, tip: None, depth, offer: None });
            self.notes_at(note.notes, depth + 1);
        }
    }

    /// A tip for the last line or field.
    pub fn tip(&mut self, words: String) {
        if let Some(
            BehaviorFormItem::Text { tip, .. }
            | BehaviorFormItem::Field { tip, .. }
            | BehaviorFormItem::Check { tip, .. },
        ) = self.form.items.last_mut()
        {
            *tip = Some(words);
        }
    }

    pub fn tip_of(&mut self, key: &str) {
        self.tip(self.words(key, &[]));
    }

    fn field(&mut self, key: &str, label: &str, value: String, input: BehaviorFormInput) {
        let (key, label) = (key.to_owned(), self.words(label, &[]));
        self.form.items.push(BehaviorFormItem::Field { key, label, value, input, tip: None, error: None });
    }

    pub fn text(&mut self, values: &Values, key: &str, label: &str, default: &str) {
        self.field(key, label, values.text(key, default), BehaviorFormInput::Text);
    }

    /// A field with a number. Gives the default for a text that is none, which the field says then.
    pub fn number(&mut self, values: &Values, key: &str, label: &str, default: i64, range: (i64, i64)) -> i64 {
        let number = values.number(self.shown, key, default, range);
        let value = number.as_ref().map_or_else(|_| values.text(key, ""), i64::to_string);
        self.field(key, label, value, BehaviorFormInput::Number);
        self.said(number, default)
    }

    pub fn float(&mut self, values: &Values, key: &str, label: &str) {
        let number = values.float(self.shown, key);
        self.field(key, label, values.text(key, "0"), BehaviorFormInput::Number);
        self.said(number, 0.0);
    }

    fn said<T>(&mut self, number: Result<T>, default: T) -> T {
        number.unwrap_or_else(|wrong| {
            if let Some(BehaviorFormItem::Field { error, .. }) = self.form.items.last_mut() {
                *error = Some(wrong.message);
            }
            default
        })
    }

    pub fn choice(&mut self, key: &str, label: &str, value: String, options: Vec<Choice>) {
        self.field(key, label, value, BehaviorFormInput::Choice { options });
    }

    /// An event or a variable to choose. Gives its index when there is one.
    pub fn name(&mut self, values: &Values, key: &str, of: BehaviorContents) -> Option<i32> {
        let (label, hint) = match of {
            BehaviorContents::Events => ("HAVOK_BehaviorIndex_Role_Event", "HAVOK_BehaviorActions_Pick_Event"),
            _ => ("HAVOK_BehaviorIndex_Role_Variable", "HAVOK_BehaviorActions_Pick_Variable"),
        };
        let index = values.index(key);
        let behavior = self.shown.behavior();
        let name = of.role().and_then(|role| behavior.names(role)?.get(index));
        let text = name.map_or_else(|| self.words(hint, &[]), |name| format!("{index}: {name}"));
        self.field(key, label, index.to_string(), BehaviorFormInput::Name { of, text });
        name.map(|_| index)
    }

    pub fn check(&mut self, values: &Values, key: &str, label: &str, default: bool) -> bool {
        let value = values.is(key, default);
        let (key, label) = (key.to_owned(), self.words(label, &[]));
        self.form.items.push(BehaviorFormItem::Check { key, label, value, tip: None });
        value
    }

    pub fn ticks(&mut self, values: &Values, key: &str, label: String, names: Vec<String>) {
        let ticked = values.ticked(key, &names);
        self.form.items.push(BehaviorFormItem::Ticks { key: key.to_owned(), label, names, ticked });
    }
}

impl Shown<'_> {
    pub(super) fn get(&self, id: u32) -> Result<Place> {
        self.place(id).ok_or_else(gone)
    }

    pub(super) fn get_all(&self, ids: &[u32]) -> Result<Vec<Place>> {
        ids.iter().map(|id| self.get(*id)).collect()
    }
}

impl BehaviorForm {
    /// The key of the title, which is also the name of the step.
    fn title(&self) -> &'static str {
        match self {
            Self::AddAnimation { .. } => "HAVOK_BehaviorActions_Add_Animation",
            Self::CloneState { .. } => "HAVOK_BehaviorActions_Clone_State",
            Self::AddTransition { .. } => "HAVOK_BehaviorActions_Add_Transition",
            Self::NewAction { .. } => "HAVOK_NewAction_Title",
            Self::Duplicate { .. } => "HAVOK_BehaviorActions_Duplicate_Selector",
            Self::Delete { .. } => "HAVOK_BehaviorActions_Delete_Selector",
            Self::BindVariable { .. } => "HAVOK_BehaviorActions_Bind_Variable",
            Self::AddVariable => "HAVOK_BehaviorActions_Add_Variable",
            Self::DuplicateVariable { .. } => "HAVOK_BehaviorActions_Duplicate_Variable",
            Self::DeleteVariable { .. } => "HAVOK_BehaviorActions_Delete_Variable",
            Self::AddEvent => "HAVOK_BehaviorActions_Add_Event",
            Self::DeleteEvents { .. } => "HAVOK_BehaviorActions_Delete_Event",
            Self::Paste { .. } => "HAVOK_CrossPaste_Title",
        }
    }

    fn describe(&self, page: &mut Page, values: &Values) -> Result<()> {
        let shown = page.shown;
        page.form.title = shown.title(self.title());
        match self {
            Self::AddAnimation { selector } => generators::add_animation(page, values, &shown.get(*selector)?),
            Self::CloneState { state } => states::clone(page, values, &shown.get(*state)?),
            Self::AddTransition { machine, from, to } => {
                states::Transition::of(shown, [*machine, *from, *to])?.describe(page, values)
            }
            Self::NewAction { object } => states::new_action(page, values, &shown.get(*object)?),
            Self::Duplicate { object } => generators::duplicate(page, values, &shown.get(*object)?),
            Self::Delete { objects } => generators::delete(page, &shown.get_all(objects)?),
            Self::BindVariable { object } => variables::bind(page, values, &shown.get(*object)?),
            Self::AddVariable => variables::add(page, values),
            Self::DuplicateVariable { variable } => {
                variables::duplicate(page, values, index_of(&shown.get(*variable)?)?)
            }
            Self::DeleteVariable { variable } => variables::delete(page, index_of(&shown.get(*variable)?)?),
            Self::AddEvent => variables::add_event(page, values),
            Self::DeleteEvents { events } => variables::delete_events(page, &indexes_of(shown, events)?),
            Self::Paste { target } => {
                let target = target.map(|target| shown.get(target)).transpose()?;
                clipboard::describe(page, values, target.as_ref())?;
            }
        }
        Ok(())
    }

    fn apply(&self, shown: &Shown, edit: &mut BehaviorEdit, values: &Values) -> Result<Made> {
        match self {
            Self::AddAnimation { selector } => generators::apply_animation(shown, edit, values, &shown.get(*selector)?),
            Self::CloneState { state } => states::apply_clone(shown, edit, values, &shown.get(*state)?),
            Self::AddTransition { machine, from, to } => {
                states::Transition::of(shown, [*machine, *from, *to])?.apply(shown, edit, values)
            }
            Self::NewAction { object } => states::apply_action(shown, edit, values, &shown.get(*object)?),
            Self::Duplicate { object } => generators::apply_duplicate(shown, edit, values, &shown.get(*object)?),
            Self::Delete { objects } => {
                let objects = shown.get_all(objects)?;
                edit.run(|op| op.delete_generators(&objects)).map(|()| Made::Nothing)
            }
            Self::BindVariable { object } => variables::apply_bind(shown, edit, values, &shown.get(*object)?),
            Self::AddVariable => variables::apply_add(shown, edit, values),
            Self::DuplicateVariable { variable } => {
                let index = index_of(&shown.get(*variable)?)?;
                let name = variables::copy_name(shown, values, index);
                edit.run(|op| op.duplicate_variable(index, &name)).map(Made::Variable)
            }
            Self::DeleteVariable { variable } => {
                let index = index_of(&shown.get(*variable)?)?;
                edit.run(|op| op.delete_variable(index)).map(|()| Made::Nothing)
            }
            Self::AddEvent => edit.run(|op| op.add_event(&values.text("name", ""))).map(Made::Event),
            Self::DeleteEvents { events } => {
                let events = indexes_of(shown, events)?;
                edit.run(|op| op.delete_events(&events)).map(|()| Made::Nothing)
            }
            Self::Paste { target } => {
                let target = target.map(|target| shown.get(target)).transpose()?;
                clipboard::apply(shown, edit, values, target.as_ref())
            }
        }
    }
}

fn index_of(name: &Place) -> Result<i32> {
    super::super::index_of(name).ok_or_else(gone)
}

fn indexes_of(shown: &Shown, names: &[u32]) -> Result<Vec<i32>> {
    shown.get_all(names)?.iter().map(index_of).collect()
}
