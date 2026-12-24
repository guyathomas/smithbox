//! The fields of a row (`CellSearchEngine.cs`).

use sb_contract::{AppError, Project, Result};
use sb_params::{parse_integer, Param, Value};

use super::context::{RowRef, SearchContext};
use super::language::{self, Command, Condition, Given, Outcome, Prepared, Test};
use crate::bank::{Bank, ParamDoc};
use crate::edit_core::ParamField;

pub(super) const COMMANDS: &[Command] = &[
    Command::new("field_value", &["PARAM_CSE_Field_Value_Hint"], "PARAM_CSE_Field_Value_TT"),
    Command::new(
        "field_range",
        &["PARAM_CSE_Field_Range_Hint_1", "PARAM_CSE_Field_Range_Hint_2"],
        "PARAM_CSE_Field_Range_TT",
    ),
    Command::new("modified", &[], "PARAM_CSE_Modified_TT"),
    Command::for_others("auxmodified", &["PARAM_CSE_AuxModified_Hint"], "PARAM_CSE_AuxModified_TT"),
    Command::new("sftype", &["PARAM_CSE_SfType_Hint"], "PARAM_CSE_SfType_TT"),
    Command::new("default_value", &[], "PARAM_CSE_DefaultValue_TT"),
    Command::new("", &["PARAM_CSE_Default_Hint"], "PARAM_CSE_Default_TT"),
];

/// `ID` and `Name`, else the first field with that internal name. `\s` can stand for a space.
pub(super) fn find(param: &Param, name: &str) -> Option<ParamField> {
    ParamField::of(param, name).or_else(|| ParamField::of(param, &name.replace(r"\s", " ")))
}

fn all(param: &Param) -> impl Iterator<Item = ParamField> + '_ {
    [ParamField::Id, ParamField::Name].into_iter().chain(param.columns().iter().copied().map(ParamField::Column))
}

/// `sftype f32 && !Weight`
#[derive(Debug, Clone)]
pub struct FieldSearch {
    conditions: Vec<Condition>,
    lenient: bool,
}

/// A field of a row.
pub(super) struct FieldOf<'r> {
    pub row: RowRef<'r>,
    pub field: ParamField,
}

/// A [`FieldSearch`] that can be run on many rows.
pub struct PreparedFields<'a>(Prepared<'a, FieldOf<'a>>);

impl<'a> PreparedFields<'a> {
    pub fn run(&self, row: RowRef<'a>) -> Result<Vec<ParamField>> {
        let fields = all(row.doc.param()).map(|field| FieldOf { row, field });
        Ok(self.0.run(fields.collect())?.into_iter().map(|found| found.field).collect())
    }

    pub fn matches(&self, row: RowRef<'a>, field: ParamField) -> Result<bool> {
        self.0.matches(&FieldOf { row, field })
    }
}

impl FieldSearch {
    /// Mistakes in the text come out when it is run.
    pub fn parse(text: &str, lenient: bool) -> Self {
        Self { conditions: language::parse(COMMANDS, text), lenient }
    }

    /// The fields of a row that match, in their order.
    pub fn run(&self, project: &Project, view: u32, row: u32) -> Result<Vec<ParamField>> {
        let cx = SearchContext::new(project, view)?;
        let found = cx.banks.find(row).and_then(|(doc, index)| RowRef::new(doc, index));
        let row = found.ok_or_else(|| AppError::not_found("The row isn't there any more"))?;
        let fields = self.prepare(&cx, row.doc)?.run(row)?;
        Ok(fields)
    }

    /// For the rows of a param, of whatever bank.
    pub fn prepare<'a>(&self, cx: &'a SearchContext<'a>, doc: &'a ParamDoc) -> Result<PreparedFields<'a>> {
        language::prepare(cx, &self.conditions, self.lenient, |given| filter(given, doc)).map(PreparedFields)
    }
}

/// The internal type of the paramdef, which mostly is `s32`, `f32` and so on.
fn internal_type<'a>(param: &'a Param, field: &ParamField) -> &'a str {
    match field {
        ParamField::Id => "_int",
        ParamField::Name => "_string",
        ParamField::Column(column) => param.field(column).map_or("", |field| &field.internal_type),
    }
}

fn filter<'a>(given: Given<'a>, doc: &'a ParamDoc) -> Outcome<Test<'a, FieldOf<'a>>> {
    let cx = given.cx;
    let param = doc.param();
    // Failing only when there is a row
    let need = move |bank: &'a Bank, key: &'static str| {
        let other = bank.get(&doc.name);
        move || other.ok_or_else(|| cx.invalid(key, &[]))
    };
    Ok(match given.name {
        "field_value" | "field_range" => {
            let least = given.args[0].clone();
            let most = given.args.get(1).unwrap_or(&least).clone();
            let primary = need(&cx.banks.primary, "PARAM_CSE_Field_Value_No_Param");
            Box::new(move |FieldOf { row, field }| {
                let primary = primary()?;
                let (Some(row), Some(field)) = (row.equivalent(primary), field.in_other(param, primary.param())) else {
                    return Ok(false);
                };
                let value = row.value(&field)?.to_string();
                Ok(is_between(&value, &least, &most, internal_type(primary.param(), &field)))
            })
        }
        "modified" => {
            let vanilla = need(&cx.banks.vanilla, "PARAM_CSE_Modified_No_Param");
            Box::new(move |FieldOf { row, field }| {
                let vanilla = vanilla()?;
                let Some(other) = row.equivalent(vanilla) else { return Ok(true) };
                differs(row, &other, field)
            })
        }
        "auxmodified" => {
            let other = cx.banks.others.iter().find(|bank| bank.name() == given.args[0]);
            let other = other.ok_or_else(|| cx.invalid("PARAM_CSE_AuxModified_No_ParamBank", &[]))?;
            let other = need(other, "PARAM_CSE_AuxModified_No_Aux_Param");
            let vanilla = need(&cx.banks.vanilla, "PARAM_CSE_AuxModified_No_Vanilla_Param");
            Box::new(move |FieldOf { row, field }| {
                let (other, vanilla) = (other()?, vanilla()?);
                let Some(theirs) = row.equivalent(other) else { return Ok(false) };
                let Some(vanilla) = row.equivalent(vanilla) else { return Ok(true) };
                // A field that this project has and the other doesn't
                let Some(field) = field.in_other(param, other.param()) else { return Ok(true) };
                differs(&theirs, &vanilla, &field)
            })
        }
        "sftype" => {
            // Always the whole type
            let pattern = sb_core::pattern::Pattern::with(format!("^{}$", given.args[0]), given.lenient);
            let pattern = pattern.map_err(|error| cx.pattern_error(&error))?;
            Box::new(move |FieldOf { field, .. }| Ok(cx.is_match(&pattern, internal_type(param, field))?))
        }
        "default_value" => {
            let meta = param.applied_paramdef().and_then(|def| cx.assets.meta(&def.param_type));
            let primary = need(&cx.banks.primary, "PARAM_CSE_DefaultValue_No_Param");
            Box::new(move |FieldOf { row, field }| {
                let primary = primary()?;
                let (Some(row), Some(field @ ParamField::Column(column))) =
                    (row.equivalent(primary), field.in_other(param, primary.param()))
                else {
                    return Ok(false);
                };
                let default = meta.and_then(|meta| meta.fields.get(column.field_index())?.default_value.as_ref());
                // Without a default every value is one
                Ok(match default {
                    Some(default) => row.value(&field)?.to_string() == *default,
                    None => true,
                })
            })
        }
        _ => {
            let pattern = given.pattern(0)?;
            let text = given.args[0].clone();
            let names = param.applied_paramdef().filter(|_| given.lenient);
            let names = names.and_then(|def| cx.assets.param_annotation(&def.param_type, &cx.language));
            Box::new(move |FieldOf { field, .. }| {
                let column = match field {
                    ParamField::Id => return Ok(text == "ID"),
                    ParamField::Name => return Ok(text == "Name"),
                    ParamField::Column(column) => column,
                };
                let Some(field) = param.field(column) else { return Ok(false) };
                let name = names.and_then(|names| names.fields.get(&field.internal_name)).map(|field| &field.name);
                Ok(name.is_some_and(|name| !name.is_empty()) && cx.is_match(&pattern, name.map_or("", |name| name))?
                    || cx.is_match(&pattern, &field.internal_name)?)
            })
        }
    })
}

/// A field that the other doesn't have counts as different.
fn differs(row: &RowRef, other: &RowRef, field: &ParamField) -> Outcome<bool> {
    let Some(theirs) = field.in_other(row.doc.param(), other.doc.param()) else { return Ok(true) };
    Ok(row.value(field)? != other.value(&theirs)?)
}

/// Compares texts as numbers of the field's type. Of another type, or when one isn't such a number, nothing matches.
fn is_between(value: &str, least: &str, most: &str, internal_type: &str) -> bool {
    fn integers<T: TryFrom<i128> + PartialOrd>(texts: [&str; 3]) -> bool {
        let [Ok(value), Ok(least), Ok(most)] = texts.map(parse_integer::<T>) else { return false };
        value >= least && value <= most
    }
    let texts = [value, least, most];
    match internal_type {
        "s8" => integers::<i8>(texts),
        "u8" => integers::<u8>(texts),
        "s16" => integers::<i16>(texts),
        "u16" => integers::<u16>(texts),
        "s32" => integers::<i32>(texts),
        "u32" => integers::<u32>(texts),
        "f32" => {
            let numbers = texts.map(|text| Value::Text(text.to_owned()).to_f64());
            matches!(numbers, [Ok(value), Ok(least), Ok(most)] if value >= least && value <= most)
        }
        _ => false,
    }
}
