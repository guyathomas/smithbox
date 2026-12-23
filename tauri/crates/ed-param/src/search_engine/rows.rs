//! The rows of a param (`RowSearchEngine.cs`).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering::Relaxed;

use sb_contract::{AppError, DocId, Project, Result};
use sb_params::{Column, Value};

use super::context::{column, RowRef, SearchContext};
use super::fields::{find, FieldSearch};
use super::language::{self, nested, Command, Condition, Given, Outcome, Test};
use crate::bank::{Against, Bank, ParamDoc};
use crate::edit_core::ParamField;
use crate::finders_compare::{filtered_rows, not_here};
use crate::references::RowTexts;

pub(super) const COMMANDS: &[Command] = &[
    Command::new("all", &[], "PARAM_RSE_All_TT"),
    Command::new("modified", &[], "PARAM_RSE_Modified_TT"),
    Command::new("auxmodified", &[], "PARAM_RSE_AuxModified_TT"),
    Command::new("modifiedfilter", &[], "PARAM_RSE_ModifiedFilter_TT"),
    Command::new("named", &[], "PARAM_RSE_Named_TT"),
    Command::new("selected", &[], "PARAM_RSE_Selected_TT"),
    Command::new("added", &[], "PARAM_RSE_Added_TT"),
    Command::for_others("mergeable", &[], "PARAM_RSE_Mergable"),
    Command::for_others("conflicts", &[], "PARAM_RSE_Conflicts_TT"),
    Command::new("id", &["PARAM_RSE_ID_Hint_1"], "PARAM_RSE_ID_Hint"),
    Command::new("idrange", &["PARAM_RSE_IdRange_Hint_1", "PARAM_RSE_IdRange_Hint_2"], "PARAM_RSE_IdRange_TT"),
    Command::new("name", &["PARAM_RSE_Name_Hint_1"], "PARAM_RSE_Name_TT"),
    Command::new("prop", &["PARAM_RSE_Prop_Hint_1", "PARAM_RSE_Prop_Hint_2"], "PARAM_RSE_Prop_Hint_TT"),
    Command::new(
        "proprange",
        &["PARAM_RSE_PropRange_Hint_1", "PARAM_RSE_PropRange_Hint_2", "PARAM_RSE_PropRange_Hint_3"],
        "PARAM_RSE_PropRange_TT",
    ),
    Command::new("positive", &["PARAM_RSE_Positive_Hint_1"], "PARAM_RSE_Positive_TT"),
    Command::new("negative", &["PARAM_RSE_Negative_Hint_1"], "PARAM_RSE_Negative_TT"),
    Command::new("propref", &["PARAM_RSE_PropRef_Hint_1", "PARAM_RSE_PropRef_Hint_2"], "PARAM_RSE_PropRef_TT"),
    Command::new("propwhere", &["PARAM_RSE_PropWhere_Hint_1", "PARAM_RSE_PropWhere_Hint_2"], "PARAM_RSE_PropWhere_TT"),
    Command::new("fmg", &["PARAM_RSE_Fmg_Hint_1"], "PARAM_RSE_Fmg_TT"),
    Command::new(
        "vanillaprop",
        &["PARAM_RSE_VanillaProp_Hint_1", "PARAM_RSE_VanillaProp_Hint_2"],
        "PARAM_RSE_VanillaProp_TT",
    ),
    Command::new(
        "vanillaproprange",
        &[
            "PARAM_RSE_VanillaPropRange_Hint_1",
            "PARAM_RSE_VanillaPropRange_Hint_2",
            "PARAM_RSE_VanillaPropRange_Hint_3",
        ],
        "PARAM_RSE_VanillaPropRange_TT",
    ),
    Command::for_others(
        "auxprop",
        &["PARAM_RSE_AuxProp_Hint_1", "PARAM_RSE_AuxProp_Hint_2", "PARAM_RSE_AuxProp_Hint_3"],
        "PARAM_RSE_AuxProp_TT",
    ),
    Command::for_others(
        "auxproprange",
        &[
            "PARAM_RSE_AuxPropRange_Hint_1",
            "PARAM_RSE_AuxPropRange_Hint_2",
            "PARAM_RSE_AuxPropRange_Hint_3",
            "PARAM_RSE_AuxPropRange_Hint_4",
        ],
        "PARAM_RSE_AuxPropRange_TT",
    ),
    Command::new(
        "semijoin",
        &[
            "PARAM_RSE_SemiJoin_Hint_1",
            "PARAM_RSE_SemiJoin_Hint_2",
            "PARAM_RSE_SemiJoin_Hint_3",
            "PARAM_RSE_SemiJoin_Hint_4",
        ],
        "PARAM_RSE_SemiJoin_TT",
    ),
    Command::new("unique", &["PARAM_RSE_Unique_Hint_1"], "PARAM_RSE_Unique_TT"),
    Command::new("", &["PARAM_RSE_Default_Hint_1"], "PARAM_RSE_Default_TT"),
];

/// `modified && prop weight ^1$`
#[derive(Debug, Clone)]
pub struct RowSearch {
    conditions: Vec<Condition>,
    lenient: bool,
}

impl RowSearch {
    /// Mistakes in the text come out when it is run.
    pub fn parse(text: &str, lenient: bool) -> Self {
        Self { conditions: language::parse(COMMANDS, text), lenient }
    }

    /// The rows of a param that match, in their order. The param can be of any bank.
    pub fn run(&self, project: &Project, view: u32, doc: DocId) -> Result<Vec<u32>> {
        let cx = SearchContext::new(project, view)?;
        let doc = cx.banks.doc(doc).ok_or_else(|| AppError::not_found("The param isn't open any more"))?;
        let rows = self.run_in(&cx, Some(project), doc, RowRef::all(doc))?;
        Ok(rows.iter().filter_map(RowRef::uid).collect())
    }

    /// Those of the given rows of a param that match. `modifiedfilter` is an error here, because the context doesn't have it.
    pub fn run_on<'a>(
        &self,
        cx: &'a SearchContext<'a>,
        doc: &'a ParamDoc,
        rows: Vec<RowRef<'a>>,
    ) -> Result<Vec<RowRef<'a>>> {
        self.run_in(cx, None, doc, rows)
    }

    fn run_in<'a>(
        &self,
        cx: &'a SearchContext<'a>,
        project: Option<&'a Project>,
        doc: &'a ParamDoc,
        rows: Vec<RowRef<'a>>,
    ) -> Result<Vec<RowRef<'a>>> {
        language::prepare(cx, &self.conditions, self.lenient, |given| filter(given, project, doc))?.run(rows)
    }
}

const MAX_DEPTH: u32 = 20;

type RowTest<'a> = Test<'a, RowRef<'a>>;

fn is_changed<'a>(cx: &'a SearchContext<'a>, doc: &'a ParamDoc, against: Against) -> RowTest<'a> {
    let changed = cx.banks.changed_rows(doc.id, against);
    Box::new(move |row| Ok(row.uid().is_some_and(|uid| changed.contains(&uid))))
}

/// The IDs of the rows that another project changed, compared with both the game and this project.
fn changed_by_others(cx: &SearchContext, doc: &ParamDoc) -> Vec<HashSet<i32>> {
    let of_bank = |bank: &Bank| {
        let doc = bank.get(&doc.name)?;
        // Rows with the same ID count together
        let vanilla = changed_ids(cx, doc, Against::Vanilla);
        Some(&vanilla & &changed_ids(cx, doc, Against::Project))
    };
    cx.banks.others.iter().filter_map(of_bank).collect()
}

fn changed_ids(cx: &SearchContext, doc: &ParamDoc, against: Against) -> HashSet<i32> {
    let changed = cx.banks.changed_rows(doc.id, against);
    changed.iter().filter_map(|row| Some(doc.param().rows()[doc.index(*row)?].id)).collect()
}

fn changed_here(cx: &SearchContext, doc: &ParamDoc) -> HashSet<i32> {
    let doc = cx.banks.primary.get(&doc.name);
    doc.map(|doc| changed_ids(cx, doc, Against::Vanilla)).unwrap_or_default()
}

/// Reads a field of a row, for which there has to be one.
fn field_of<'a>(cx: &'a SearchContext<'a>, doc: &'a ParamDoc, field: &str) -> impl Fn(&RowRef) -> Result<Value> + 'a {
    let (column, field) = (column(doc.param(), field), field.to_owned());
    move |row| row.column_value(column.ok_or_else(|| cx.unknown_field(&field))?)
}

fn matches_field<'a>(given: &Given<'a>, doc: &'a ParamDoc, field: usize) -> Outcome<RowTest<'a>> {
    let (cx, pattern) = (given.cx, given.pattern(field + 1)?);
    let value = field_of(cx, doc, &given.args[field]);
    Ok(Box::new(move |row| Ok(cx.is_match(&pattern, &value(row)?.to_string())?)))
}

/// `Convert.ToDouble`: a text is read as a number, and bytes are none.
fn number(cx: &SearchContext, field: &str, value: &Value) -> Outcome<f64> {
    Ok(value.to_f64().map_err(|_| cx.invalid("PARAM_SE_Error_Not_Numeric", &[&field, &value.to_string()]))?)
}

fn field_is<'a>(given: &Given<'a>, doc: &'a ParamDoc, field: usize, test: impl Fn(f64) -> bool + 'a) -> RowTest<'a> {
    let (cx, name) = (given.cx, given.args[field].clone());
    let value = field_of(cx, doc, &name);
    Box::new(move |row| Ok(test(number(cx, &name, &value(row)?)?)))
}

fn field_between<'a>(given: &Given<'a>, doc: &'a ParamDoc, field: usize) -> Outcome<RowTest<'a>> {
    let (least, most) = (given.number(field + 1)?, given.number(field + 2)?);
    Ok(field_is(given, doc, field, move |value| value >= least && value <= most))
}

/// Tests the row that another bank has in place of each. Where it has none, nothing matches.
fn in_bank<'a>(
    bank: &'a Bank,
    doc: &'a ParamDoc,
    test: impl FnOnce(&'a ParamDoc) -> Outcome<RowTest<'a>>,
) -> Outcome<RowTest<'a>> {
    let Some(other) = bank.get(&doc.name) else { return Ok(Box::new(|_| Ok(false))) };
    let test = test(other)?;
    Ok(Box::new(move |row| match row.equivalent(other) {
        Some(row) => test(&row),
        None => Ok(false),
    }))
}

fn other<'a>(given: &Given<'a>) -> Outcome<&'a Bank> {
    let bank = given.cx.banks.others.iter().find(|bank| bank.name() == given.args[0]);
    Ok(bank.ok_or_else(|| given.cx.invalid("PARAM_RSE_AuxProp_Error_Missing_AuxBank", &[&given.args[0]]))?)
}

fn find_field(cx: &SearchContext, doc: &ParamDoc, field: &str, error: &str) -> Outcome<ParamField> {
    Ok(find(doc.param(), field).ok_or_else(|| cx.invalid(error, &[&field]))?)
}

/// So that equal values have equal texts: 0 and -0 are.
fn key(value: &Value) -> String {
    match value {
        Value::F32(number) if *number == 0.0 => "0".to_owned(),
        Value::F64(number) if *number == 0.0 => "0".to_owned(),
        _ => value.to_string(),
    }
}

fn filter<'a>(given: Given<'a>, project: Option<&'a Project>, doc: &'a ParamDoc) -> Outcome<RowTest<'a>> {
    let cx = given.cx;
    let banks = cx.banks;
    Ok(match given.name {
        "all" => Box::new(|_| Ok(true)),
        "modified" => is_changed(cx, doc, Against::Vanilla),
        "auxmodified" => is_changed(cx, doc, Against::Project),
        "modifiedfilter" => {
            let rows = filtered_rows(project.ok_or_else(|| not_here(&cx.texts))?, doc)?;
            Box::new(move |row| Ok(row.uid().is_some_and(|uid| rows.contains(&uid))))
        }
        "named" => Box::new(|row| Ok(row.name.is_some_and(|name| !name.is_empty()))),
        "selected" => {
            let selected: HashSet<_> = cx.selected.iter().copied().collect();
            Box::new(move |row| Ok(row.uid().is_some_and(|uid| selected.contains(&uid))))
        }
        "added" => {
            let vanilla = banks.vanilla.get(&doc.name);
            Box::new(move |row| Ok(vanilla.is_none_or(|vanilla| vanilla.rows_with_id(row.id).len() == 0)))
        }
        "mergeable" => {
            let (ours, theirs) = (changed_here(cx, doc), changed_by_others(cx, doc));
            Box::new(move |row| {
                Ok(!ours.contains(&row.id) && theirs.iter().filter(|ids| ids.contains(&row.id)).count() == 1)
            })
        }
        "conflicts" => {
            let (ours, theirs) = (changed_here(cx, doc), changed_by_others(cx, doc));
            Box::new(move |row| {
                let others = theirs.iter().filter(|ids| ids.contains(&row.id)).count();
                Ok(usize::from(ours.contains(&row.id)) + others > 1)
            })
        }
        "id" => {
            // Not lower case as in C#, because that changes what an escape means
            let pattern = given.pattern(0)?;
            Box::new(move |row| Ok(cx.is_match(&pattern, &row.id.to_string())?))
        }
        "idrange" => {
            let (least, most) = (given.number(0)?, given.number(1)?);
            Box::new(move |row| Ok(f64::from(row.id) >= least && f64::from(row.id) <= most))
        }
        "name" => {
            let pattern = given.pattern(0)?;
            Box::new(move |row| Ok(cx.is_match(&pattern, row.name.unwrap_or_default())?))
        }
        "prop" => matches_field(&given, doc, 0)?,
        "proprange" => field_between(&given, doc, 0)?,
        "positive" => field_is(&given, doc, 0, |value| value > 0.0),
        "negative" => field_is(&given, doc, 0, |value| value < 0.0),
        "propref" => refers_to(&given, doc)?,
        "propwhere" => {
            let field = find_field(cx, doc, &given.args[0], "PARAM_SE_Error_Unknown_Field")?;
            let search = nested(FieldSearch::parse(&given.args[1], given.lenient).prepare(cx, doc))?;
            Box::new(move |row| nested(search.matches(*row, field)))
        }
        "fmg" => {
            let pattern = given.pattern(0)?;
            let texts = RowTexts::searched(cx.project, &doc.name);
            Box::new(move |row| Ok(texts.text(row.id).map_or(Ok(false), |text| cx.is_match(&pattern, text))?))
        }
        "vanillaprop" => in_bank(&banks.vanilla, doc, |other| matches_field(&given, other, 0))?,
        "vanillaproprange" => in_bank(&banks.vanilla, doc, |other| field_between(&given, other, 0))?,
        "auxprop" => in_bank(other(&given)?, doc, |other| matches_field(&given, other, 1))?,
        "auxproprange" => in_bank(other(&given)?, doc, |other| field_between(&given, other, 1))?,
        "semijoin" => {
            let target = banks.primary.get(&given.args[1]);
            let target =
                target.ok_or_else(|| cx.invalid("PARAM_RSE_SemiJoin_Error_Cannot_Find_Param", &[&given.args[1]]))?;
            // Each is a call inside of the last, so a long text of them would end the program
            if cx.depth.load(Relaxed) >= MAX_DEPTH {
                return Err(cx.invalid("PARAM_SE_Error_Too_Deep", &[]).into());
            }
            cx.depth.fetch_add(1, Relaxed);
            let search = RowSearch::parse(&given.args[3], given.lenient);
            let rows = search.run_in(cx, project, target, RowRef::all(target));
            cx.depth.fetch_sub(1, Relaxed);
            let rows = nested(rows)?;
            let field = find_field(cx, target, &given.args[2], "PARAM_RSE_SemiJoin_Error_Cannot_Find_Field")?;
            let values = rows.iter().map(|row| Ok(row.value(&field)?.to_string())).collect::<Outcome<HashSet<_>>>()?;
            let field = find_field(cx, doc, &given.args[0], "PARAM_RSE_SemiJoin_Error_Cannot_Find_Field")?;
            Box::new(move |row| Ok(values.contains(&row.value(&field)?.to_string())))
        }
        "unique" => {
            let field = find_field(cx, doc, &given.args[0], "PARAM_RSE_Unique_Error_Cannot_Find_Field")?;
            // Among all rows, not only those that are left
            let mut counts = HashMap::<_, usize>::new();
            for row in RowRef::all(doc) {
                *counts.entry(key(&row.value(&field)?)).or_default() += 1;
            }
            Box::new(move |row| Ok(counts.get(&key(&row.value(&field)?)).is_none_or(|count| *count < 2)))
        }
        // In mass edit a condition without a name is a mistake that must not reach any row
        _ if !given.lenient => Box::new(|_| Ok(false)),
        _ => {
            let pattern = given.pattern(0)?;
            let texts = RowTexts::searched(cx.project, &doc.name);
            Box::new(move |row| {
                let name = row.name.unwrap_or_default();
                Ok(cx.is_match(&pattern, name)?
                    || cx.is_match(&pattern, &row.id.to_string())?
                    || texts.text(row.id).map_or(Ok(false), |text| cx.is_match(&pattern, text))?)
            })
        }
    })
}

/// Whether a row that a field refers to has such a name. As in C#, without the conditions and offsets of the references.
fn refers_to<'a>(given: &Given<'a>, doc: &'a ParamDoc) -> Outcome<RowTest<'a>> {
    let cx = given.cx;
    let pattern = given.pattern(1)?;
    let name = given.args[0].clone();
    let column: Option<&Column> = column(doc.param(), &name);
    let def = doc.param().applied_paramdef();
    let meta =
        def.zip(column).and_then(|(def, column)| cx.assets.meta(&def.param_type)?.fields.get(column.field_index()));
    let targets: Vec<_> =
        meta.map_or(&[][..], |meta| &meta.refs).iter().filter_map(|to| cx.banks.primary.get(&to.param)).collect();
    let value = field_of(cx, doc, &name);
    Ok(Box::new(move |row| {
        let value = value(row)?;
        // Rounds a number with decimals, and has no row for one that is too large
        let id = match &value {
            Value::Bytes(_) | Value::Text(_) => number(cx, &name, &value)?.round_ties_even(),
            _ => value.to_f64()?.round_ties_even(),
        };
        if !(f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&id) {
            return Ok(false);
        }
        for target in &targets {
            let found = target.rows_with_id(id as i32).next();
            let found = found.and_then(|index| target.param().rows()[index].name.as_deref());
            let exists = target.rows_with_id(id as i32).len() > 0;
            if exists && cx.is_match(&pattern, found.unwrap_or_default())? {
                return Ok(true);
            }
        }
        Ok(false)
    }))
}
