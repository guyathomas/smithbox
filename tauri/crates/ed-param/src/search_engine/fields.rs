//! The fields of a row (`CellSearchEngine.cs`).

use sb_contract::{AppError, Project, Result};
use sb_params::{parse_integer, Column, Param, Value};

use super::context::{column, RowRef, SearchContext};
use super::language::{self, Command, Condition, Given, Outcome, Prepared, Test};
use crate::bank::{Bank, ParamDoc};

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

/// Something of a row that has a value: the C# counts its ID and its name as fields too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchField {
    Id,
    Name,
    Column(Column),
}

impl SearchField {
    /// `ID` and `Name`, else the first field with that name.
    pub fn find(param: &Param, name: &str) -> Option<Self> {
        match name {
            "ID" => Some(Self::Id),
            "Name" => Some(Self::Name),
            _ => column(param, name).copied().map(Self::Column),
        }
    }

    pub fn all(param: &Param) -> Vec<Self> {
        [Self::Id, Self::Name].into_iter().chain(param.columns().iter().copied().map(Self::Column)).collect()
    }

    pub fn value(&self, row: &RowRef) -> Result<Value> {
        match self {
            Self::Id => Ok(Value::I32(row.id)),
            Self::Name => Ok(Value::Text(row.name.unwrap_or_default().to_owned())),
            Self::Column(column) => row.value(column),
        }
    }

    /// The same field in the param of another bank, which can be of another version.
    fn of(&self, other: &Param) -> Option<Self> {
        let Self::Column(column) = self else { return Some(*self) };
        let other = other.columns().iter().find(|other| other.field_index() == column.field_index());
        other.copied().map(Self::Column)
    }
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
    pub field: SearchField,
}

/// A [`FieldSearch`] that can be run on many rows.
pub struct PreparedFields<'a>(Prepared<'a, FieldOf<'a>>);

impl<'a> PreparedFields<'a> {
    pub fn run(&self, row: RowRef<'a>) -> Result<Vec<SearchField>> {
        let fields = SearchField::all(row.doc.param()).into_iter().map(|field| FieldOf { row, field });
        Ok(self.0.run(fields.collect())?.into_iter().map(|found| found.field).collect())
    }

    pub fn matches(&self, row: RowRef<'a>, field: SearchField) -> Result<bool> {
        self.0.matches(&FieldOf { row, field })
    }
}

impl FieldSearch {
    /// Mistakes in the text come out when it is run.
    pub fn parse(text: &str, lenient: bool) -> Self {
        Self { conditions: language::parse(COMMANDS, text), lenient }
    }

    /// The fields of a row that match, in their order.
    pub fn run(&self, project: &Project, view: u32, row: u32) -> Result<Vec<SearchField>> {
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
fn internal_type<'a>(param: &'a Param, field: &SearchField) -> &'a str {
    match field {
        SearchField::Id => "_int",
        SearchField::Name => "_string",
        SearchField::Column(column) => param.field(column).map_or("", |field| &field.internal_type),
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
                let (Some(row), Some(field)) = (row.equivalent(primary), field.of(primary.param())) else {
                    return Ok(false);
                };
                let value = field.value(&row)?.to_string();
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
                let Some(field) = field.of(other.param()) else { return Ok(true) };
                differs(&theirs, &vanilla, &field)
            })
        }
        "sftype" => {
            // Always the whole type
            let pattern = super::pattern::Pattern::with(format!("^{}$", given.args[0]), given.lenient);
            let pattern = pattern.map_err(|error| cx.pattern_error(&error))?;
            Box::new(move |FieldOf { field, .. }| Ok(cx.is_match(&pattern, internal_type(param, field))?))
        }
        "default_value" => {
            let meta = param.applied_paramdef().and_then(|def| cx.assets.meta(&def.param_type));
            let primary = need(&cx.banks.primary, "PARAM_CSE_DefaultValue_No_Param");
            Box::new(move |FieldOf { row, field }| {
                let primary = primary()?;
                let (Some(row), Some(field @ SearchField::Column(column))) =
                    (row.equivalent(primary), field.of(primary.param()))
                else {
                    return Ok(false);
                };
                let default = meta.and_then(|meta| meta.fields.get(column.field_index())?.default_value.as_ref());
                // Without a default every value is one
                Ok(match default {
                    Some(default) => field.value(&row)?.to_string() == *default,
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
                    SearchField::Id => return Ok(text == "ID"),
                    SearchField::Name => return Ok(text == "Name"),
                    SearchField::Column(column) => column,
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
fn differs(row: &RowRef, other: &RowRef, field: &SearchField) -> Outcome<bool> {
    let Some(theirs) = field.of(other.doc.param()) else { return Ok(true) };
    Ok(field.value(row)? != theirs.value(other)?)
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
