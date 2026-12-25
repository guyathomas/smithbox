//! `bhv/object`: what the Properties window shows of an object (`BhvProperties.cs`, `BhvDisplay.FieldTable`).
//!
//! Its paths: `info/…` for what can't be edited, `value/<BhvValue>`, and for raw data `<BhvRecordKind>` or `DA/<index>` with the
//! known fields at `…/0x12`, the length at `…/length` and the bytes at `…/hex`. The groups of raw data start open.

use std::sync::Arc;

use sb_contract::props::{Choice, Options};
use sb_contract::{
    Action, AppError, Decoration, DocId, Project, PropertyEdit, PropertyProvider, PropertyRow, Registry, Result,
    Target, Widget,
};
use sb_core::props::{format, parse, step};
use sb_fields::{FieldType, Value as Plain};
use sb_params::format_f32;
use sb_scripts::bhv::{Bhv, State};
use sb_settings::{Localization, Settings};
use serde::Serialize;
use serde_json::json;
use ts_rs::TS;

use super::edits::gone;
use super::info::{siblings, BhvCounts};
use super::meaning::{FieldsOf, Meaning};
use super::records::{animation_users, incoming};
use super::{number, words};
use crate::bhv_backend::labels::{kind_label, state_label};
use crate::bhv_backend::{
    count_state_refs, data, fields, BhvBank, BhvChange, BhvEdit, BhvEnum, BhvField, BhvFieldType, BhvFile, BhvPlace,
    BhvRecordKind, BhvValue, MAX_DATA_LENGTH,
};

pub const OBJECTS: &str = "bhv/object";

pub(super) fn register(r: &mut Registry) {
    r.provider(OBJECTS, Arc::new(ObjectProperties));
}

struct ObjectProperties;

fn object_of<'a>(project: &'a Project, target: &Target) -> Result<(&'a BhvFile, BhvPlace)> {
    match target.objects[..] {
        [id] => project.parts.get::<BhvBank>()?.find(id).ok_or_else(gone),
        [] => Err(gone()),
        _ => Err(AppError::invalid("The objects of a .bhv file can't be edited together")),
    }
}

impl PropertyProvider for ObjectProperties {
    fn rows(&self, project: &Project, target: &Target, open: &[String]) -> Result<Vec<PropertyRow>> {
        let (file, place) = object_of(project, target)?;
        let bank = project.parts.get::<BhvBank>()?;
        let words = words(project);
        let binder = &bank.binder_of(file.id)?.name;
        let (enums, bhv) = (bank.enums(), &**file.bhv());
        let of = FieldsOf { project, words: &words, enums, bhv, binder, file: file.name() };
        let has_hex = project.shared.get::<Settings>().behavior_editor.BehaviorEditor_Properties_Show_Hex;
        let mut rows = Rows { file, of, has_hex, closed: open, rows: Vec::new() };
        rows.of_object(place).ok_or_else(gone)?;
        Ok(rows.rows)
    }

    fn action(&self, project: &Project, target: &Target, edit: &PropertyEdit) -> Result<Option<Box<dyn Action>>> {
        let (file, place) = object_of(project, target)?;
        let words = words(project);
        let edit = Editing { bhv: file.bhv(), object: target.objects[0], file, place, words: &words }.edit(edit)?;
        let Some(edit) = edit else { return Ok(None) };
        Ok(BhvChange::new(project, edit)?.map(|change| Box::new(change) as Box<dyn Action>))
    }

    fn docs(&self, project: &Project, target: &Target) -> Result<Vec<DocId>> {
        Ok(vec![object_of(project, target)?.0.id])
    }

    /// The names of the values of a [`BhvEnum`].
    fn options(&self, project: &Project, name: &str) -> Result<Vec<Choice>> {
        let of = BhvEnum::ALL.into_iter().find(|of| format!("{of:?}") == name);
        let of = of.ok_or_else(|| AppError::not_found(format!("There is no enum \"{name}\"")))?;
        let mut choices: Vec<_> = project.parts.get::<BhvBank>()?.enums().values(of).into_iter().flatten().collect();
        choices.sort_by_key(|(value, _)| **value);
        Ok(choices.into_iter().map(|(value, name)| Choice { value: value.to_string(), label: name.clone() }).collect())
    }
}

/// The raw data below the known fields, for the widget `bhv/hex`.
#[derive(Debug, Clone, Serialize, TS)]
pub struct BhvHexData {
    /// The object that has it.
    pub object: u32,
    pub record: BhvRecordKind,
    /// Two digits each.
    pub bytes: String,
    pub fields: Vec<BhvHexField>,
}

/// Where a known field is.
#[derive(Debug, Clone, Serialize, TS)]
pub struct BhvHexField {
    pub offset: usize,
    pub size: usize,
    pub label: String,
    pub r#type: BhvFieldType,
}

struct Rows<'a> {
    file: &'a BhvFile,
    of: FieldsOf<'a>,
    has_hex: bool,
    closed: &'a [String],
    rows: Vec<PropertyRow>,
}

impl Rows<'_> {
    fn of_object(&mut self, place: BhvPlace) -> Option<()> {
        let (bhv, words) = (self.of.bhv, self.of.words);
        let index = siblings(bhv, place).0.to_string();
        match place {
            BhvPlace::File => {
                self.info("File", self.file.key());
                self.info("Entry_ID", &self.file.entry_id().to_string());
                self.info("Version", &bhv.version.to_string());
                self.info("Kind", kind_label(bhv.kind(), words));
                let counts = BhvCounts::of(bhv);
                let counts = [counts.states, counts.transitions, counts.conditions, counts.animations];
                let [a, b, c, d] = &counts;
                self.info("Counts", &words.format("BHV_Properties_Counts_Value", &[a, b, c, d]));
                self.info("Struct_C_Size", &format!("0x{:X}", bhv.struct_c_size));
                self.value(place, BhvValue::FileUnk02);
                self.record(place, BhvRecordKind::Preamble, "BHV_Properties_Preamble")
            }
            BhvPlace::State { state } => {
                let item = bhv.states.get(state)?;
                self.info("Index", &index);
                self.value(place, BhvValue::StateId);
                self.value(place, BhvValue::StateKind);
                self.info("Transitions", &self.transitions_of(state, item));
                self.info("Preamble_Refs", &count_state_refs(bhv, state).1.to_string());
                self.record(place, BhvRecordKind::StateBody, "BHV_Properties_Body")?;
                self.record(place, BhvRecordKind::StateData, "BHV_Properties_State_Data")
            }
            BhvPlace::Transition { state, .. } => {
                let item = place.transition(bhv)?;
                self.info("From", &state_label(bhv, number(state), words));
                self.info("Index", &index);
                self.value(place, BhvValue::TransitionTarget);
                self.info("Conditions", &item.conditions.len().to_string());
                self.record(place, BhvRecordKind::TransitionParams, "BHV_Properties_Params")
            }
            BhvPlace::Condition { .. } => {
                self.info("Index", &index);
                for value in [
                    BhvValue::ConditionType,
                    BhvValue::ConditionUnk02,
                    BhvValue::ConditionUnk03,
                    BhvValue::ConditionUnk08,
                    BhvValue::ConditionUnk0B,
                ] {
                    self.value(place, value);
                }
                self.record(place, BhvRecordKind::ConditionData, "BHV_Properties_Condition_Data")
            }
            BhvPlace::Animation { animation } => {
                self.info("Index", &index);
                self.info("Used_By", &animation_users(bhv).get(animation)?.to_string());
                self.record(place, BhvRecordKind::Animation, "BHV_Properties_Record")
            }
            BhvPlace::StructC { .. } => {
                self.info("Index", &index);
                self.record(place, BhvRecordKind::StructC, "BHV_Properties_Record")
            }
            BhvPlace::StructD { index: at } => {
                let count = bhv.struct_ds.get(at)?.struct_das.len();
                self.info("Index", &index);
                self.value(place, BhvValue::StructDUnk10);
                self.info("Struct_DA_Count", &count.to_string());
                (0..count).try_for_each(|da| {
                    let place = BhvPlace::StructDA { index: at, da };
                    let length = data(bhv, BhvRecordKind::StructDA, place)?.len();
                    let label = words.format("BHV_Properties_Struct_DA", &[&da, &length]);
                    self.group(place, BhvRecordKind::StructDA, &format!("DA/{da}"), label)
                })
            }
            BhvPlace::StructDA { index, .. } => self.of_object(BhvPlace::StructD { index }),
        }
    }

    fn transitions_of(&self, state: usize, item: &State) -> String {
        let incoming = incoming(self.of.bhv, state).count();
        self.of.words.format("BHV_Properties_Transitions_Value", &[&item.transitions.len(), &incoming])
    }

    fn info(&mut self, name: &str, text: &str) {
        let row = PropertyRow::new(format!("info/{name}"), Widget::Text { multiline: false }, text);
        let label = self.of.words.get(&format!("BHV_Properties_{name}")).to_owned();
        self.rows.push(PropertyRow { name: name.to_owned(), label, read_only: true, ..row });
    }

    fn value(&mut self, place: BhvPlace, value: BhvValue) {
        let (bhv, words) = (self.of.bhv, self.of.words);
        let Some(number) = value.get(bhv, place) else { return };
        let help = match value {
            BhvValue::StateId => "BHV_Properties_ID_TT",
            BhvValue::StateKind => "BHV_Properties_State_Kind_TT",
            BhvValue::ConditionType => "BHV_Properties_Condition_Type_TT",
            BhvValue::ConditionUnk02 => "BHV_Properties_Condition_Unk02_TT",
            _ => "",
        };
        let row = PropertyRow::new(format!("value/{value:?}"), Widget::Number { step: Some(1.0) }, number.to_string());
        let mut row = PropertyRow {
            name: format!("{value:?}"),
            label: words.get(value.label_key()).to_owned(),
            help: if help.is_empty() { String::new() } else { words.get(help).to_owned() },
            ..row
        };
        if value == BhvValue::TransitionTarget {
            let state = BhvField {
                offset: 0,
                r#type: BhvFieldType::S32,
                label_key: "",
                r#enum: None,
                refers: Some(crate::bhv_backend::BhvRefKind::State),
            };
            row.decorations.extend(self.of.meaning(&state, number.into()).map(decoration));
        }
        self.rows.push(row);
    }

    fn record(&mut self, place: BhvPlace, record: BhvRecordKind, label: &str) -> Option<()> {
        let length = data(self.of.bhv, record, place)?.len();
        let label = self.of.words.format(label, &[&length]);
        self.group(place, record, &format!("{record:?}"), label)
    }

    /// Raw data: its length if that can change, its known fields, and the bytes.
    fn group(&mut self, place: BhvPlace, record: BhvRecordKind, path: &str, label: String) -> Option<()> {
        let words = self.of.words;
        let bytes = data(self.of.bhv, record, place)?;
        let mut children = Vec::new();
        if record.is_resizable() {
            let row = PropertyRow::new("length", Widget::Number { step: Some(1.0) }, bytes.len().to_string());
            let label = words.get("BHV_Properties_Length").to_owned();
            children.push(PropertyRow { label, help: words.get("BHV_Properties_Length_TT").to_owned(), ..row });
        }
        let known = fields(self.of.bhv, record, place);
        children.extend(known.iter().filter_map(|field| Some(self.field(field, field.read(bytes)?))));
        if self.has_hex {
            let of = |field: &BhvField| BhvHexField {
                offset: field.offset,
                size: field.size(),
                label: words.get(field.label_key).to_owned(),
                r#type: field.r#type,
            };
            let data = BhvHexData {
                object: self.file.object(place)?,
                record,
                bytes: bytes.iter().map(|byte| format!("{byte:02X}")).collect(),
                fields: known.iter().map(of).collect(),
            };
            let widget = Widget::Custom { name: "bhv/hex".to_owned(), data: json!(data) };
            let label = words.get("BHV_Hex_Bytes").to_owned();
            children.push(PropertyRow { label, ..PropertyRow::new("hex", widget, "") });
        }
        let row = PropertyRow::new(path, Widget::Group, "");
        let help = words.get("BHV_Properties_Blob_TT").to_owned();
        self.rows.push(PropertyRow { label, help, children: children.len() as u32, ..row });
        if !self.closed.iter().any(|closed| closed == path) {
            let below = |row: PropertyRow| PropertyRow { path: format!("{path}/{}", row.path), depth: 1, ..row };
            self.rows.extend(children.into_iter().map(below));
        }
        Some(())
    }

    fn field(&self, field: &BhvField, value: f64) -> PropertyRow {
        let names = field.r#enum.filter(|of| self.of.enums.values(*of).is_some());
        let (widget, text) = match (names, field.r#type) {
            (Some(of), _) => (Widget::Enum { options: Options::Named(format!("{of:?}")) }, format!("{value}")),
            (None, BhvFieldType::F32) => (Widget::Number { step: Some(0.01) }, format_f32(value as f32)),
            (None, _) => (Widget::Number { step: Some(1.0) }, format!("{value}")),
        };
        let words = self.of.words;
        let offset = format!("0x{:02X}", field.offset);
        let tip = words.format("BHV_Field_Type_TT", &[&format!("{:?}", field.r#type)]);
        let mut row = PropertyRow::new(offset.clone(), widget, text);
        row.label = words.get(field.label_key).to_owned();
        row.decorations.push(Decoration::Hint { text: offset, tip: Some(tip) });
        // The name of an enum value is in the field already
        let meaning = self.of.meaning(field, value).filter(|meaning| !matches!(meaning, Meaning::Name(_)));
        row.decorations.extend(meaning.map(decoration));
        row
    }
}

fn decoration(meaning: Meaning) -> Decoration {
    match meaning {
        Meaning::Plain(text) | Meaning::Name(text) => Decoration::hint(text),
        Meaning::Missing(text) => Decoration::Warning { text, tip: None },
        Meaning::Link { text, tip, command } => {
            Decoration::Reference { text, tip: Some(tip), command: Some(command), new_view: None }
        }
    }
}

/// Finds out what an edit of a row does.
struct Editing<'a> {
    file: &'a BhvFile,
    bhv: &'a Bhv,
    object: u32,
    place: BhvPlace,
    words: &'a Localization,
}

impl Editing<'_> {
    fn edit(&self, edit: &PropertyEdit) -> Result<Option<BhvEdit>> {
        let missing = || AppError::not_found(self.words.format("PROPS_No_Field", &[&edit.path()]));
        let (group, name) = edit.path().rsplit_once('/').ok_or_else(missing)?;
        if group == "value" {
            return self.value(edit, name).ok_or_else(missing)?;
        }
        let (record, place) = self.record(group).ok_or_else(missing)?;
        let bytes = data(self.bhv, record, place).ok_or_else(missing)?;
        let object = self.file.object(place).ok_or_else(missing)?;
        if name == "length" {
            let range = (0, MAX_DATA_LENGTH as i128);
            let length = self.changed(edit, &Plain::I32(number(bytes.len())), 1.0, Some(range))?;
            let refuse = || {
                let text = length.as_integer().unwrap_or_default().to_string();
                AppError::invalid(self.words.format("BHV_Edit_Out_Of_Range", &[&text, &0, &MAX_DATA_LENGTH]))
            };
            let length = length.as_integer().and_then(|length| usize::try_from(length).ok()).ok_or_else(refuse)?;
            return Ok(Some(BhvEdit::Resize { object, record, length }));
        }
        let field = fields(self.bhv, record, place).iter().find(|field| format!("0x{:02X}", field.offset) == name);
        let field = field.ok_or_else(missing)?;
        let old = field.read(bytes).ok_or_else(missing)?;
        let to = match field.r#type {
            BhvFieldType::F32 => match self.changed(edit, &Plain::F32(old as f32), 0.01, None)? {
                Plain::F32(value) => f64::from(value),
                _ => return Err(missing()),
            },
            _ => {
                let range = field.range(self.bhv).map(|(least, most)| (least.into(), most.into()));
                self.changed(edit, &Plain::I32(old as i32), 1.0, range)?.as_integer().ok_or_else(missing)? as f64
            }
        };
        Ok(Some(BhvEdit::Field { object, record, field: *field, to }))
    }

    /// `None` when there is no such value.
    fn value(&self, edit: &PropertyEdit, name: &str) -> Option<Result<Option<BhvEdit>>> {
        use BhvValue::*;
        let all = [
            FileUnk02,
            StateId,
            StateKind,
            TransitionTarget,
            ConditionType,
            ConditionUnk02,
            ConditionUnk03,
            ConditionUnk08,
            ConditionUnk0B,
            StructDUnk10,
        ];
        let value = all.into_iter().find(|value| format!("{value:?}") == name)?;
        let (least, most) = value.range(self.bhv);
        let old = Plain::I32(value.get(self.bhv, self.place)?);
        let new = self.changed(edit, &old, 1.0, Some((least.into(), most.into())));
        Some(new.map(|new| {
            let to = new.as_integer().and_then(|to| i32::try_from(to).ok())?;
            Some(BhvEdit::Value { object: self.object, value, to })
        }))
    }

    /// The raw data that a group has, and its object.
    fn record(&self, group: &str) -> Option<(BhvRecordKind, BhvPlace)> {
        if let (Some(da), BhvPlace::StructD { index }) = (group.strip_prefix("DA/"), self.place) {
            return Some((BhvRecordKind::StructDA, BhvPlace::StructDA { index, da: da.parse().ok()? }));
        }
        use BhvRecordKind::*;
        let all = [Preamble, StateBody, StateData, TransitionParams, ConditionData, Animation, StructC];
        Some((all.into_iter().find(|record| format!("{record:?}") == group)?, self.place))
    }

    /// The value after the edit. Steps stop at the ends of the range; for what was typed [`BhvChange`] says that it is outside.
    fn changed(&self, edit: &PropertyEdit, old: &Plain, size: f64, range: Option<(i128, i128)>) -> Result<Plain> {
        let ty = if let Plain::F32(_) = old { FieldType::F32 } else { FieldType::I32 };
        match edit {
            PropertyEdit::Set { text, .. } => match text.first().and_then(Option::as_deref) {
                Some(text) => parse(&ty, text, self.words),
                None => Err(AppError::invalid(self.words.format("PROPS_Invalid_Value", &[&format(old)]))),
            },
            PropertyEdit::Step { steps, .. } => step(&ty, old, *steps, size, range, self.words),
            PropertyEdit::Revert { .. } => Err(AppError::refused(self.words.get("PROPS_No_Vanilla"))),
            _ => Err(AppError::refused(self.words.get("PROPS_Fixed_Length"))),
        }
    }
}
