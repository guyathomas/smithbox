//! Mass Edit (`HavokMassEditTool.cs`, `HavokMassEditPlanner.cs`): steps that change fields of all objects that were found. What
//! they do is worked out first and shown.

use std::collections::HashSet;
use std::sync::Arc;

use indexmap::IndexMap;
use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{AppError, Description, ListRow, ListSource, Project, Registry, Result};
use sb_edit::Edit;
use sb_fields::{FieldType, Value as Plain};
use sb_havok::reflection::{Type, TypeKind};
use sb_havok::Value;
use sb_maps::query_core::{shown_value, type_name, EditStep, FieldKind, Operator, Random};
use sb_project::vfs::Text;
use sb_settings::localization::Argument;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::assign::ApplyPlan;
use super::fields::{read, type_of, write};
use super::find::{clicked, filtered, fresh, show_match, tools, tools_mut, Found, Listed, Match};
use super::history;
use crate::behavior_core::{same, Behavior, Symbols};
use crate::behavior_ui::OfBehaviorView;
use crate::doc_model::{class_of, gone, HavokAction, HavokDocs, Place};
use crate::editor_ui::{args, text};

const STALE: &str = "HAVOK_MassEdit_Matches_Data_Stale";

pub(super) fn register(r: &mut Registry) {
    r.query("behavior/mass-edit/fields", |project, args: OfBehaviorView| fields(project, args.view));
    r.edit("behavior/mass-edit/plan", |project, args: MakePlan| make_plan(project, args));
    r.edit("behavior/mass-edit/apply", |project, args: ApplyPlan| apply(project, args));
    r.list("behavior/mass-edit/changes", Arc::new(Changes));
    r.list("behavior/mass-edit/skips", Arc::new(Skips));
}

/// A field that at least one of the objects has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
struct BehaviorEditField {
    /// Without `m_`.
    name: String,
    /// `Single`
    ty: String,
    /// How many objects have it.
    count: usize,
    kind: BehaviorFieldKind,
    /// What a step can do with it. None when none can change it.
    operators: Vec<BehaviorStepOperator>,
    /// The names of an enum's values.
    options: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
enum BehaviorFieldKind {
    Unsupported,
    Number,
    Vector,
    Bool,
    Enum,
    Text,
}

impl BehaviorFieldKind {
    fn of(kind: FieldKind) -> Self {
        match kind {
            FieldKind::Unsupported => Self::Unsupported,
            FieldKind::Number => Self::Number,
            FieldKind::Vector => Self::Vector,
            FieldKind::Bool => Self::Bool,
            FieldKind::Enum => Self::Enum,
            FieldKind::Text => Self::Text,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
enum BehaviorStepOperator {
    Set,
    Add,
    Subtract,
    MultiplyBy,
    DivideBy,
    AtLeast,
    AtMost,
    SetRandom,
    AddRandom,
    Toggle,
    Prefix,
    Suffix,
    Replace,
}

const OPERATORS: [(BehaviorStepOperator, Operator); 13] = [
    (BehaviorStepOperator::Set, Operator::Set),
    (BehaviorStepOperator::Add, Operator::Add),
    (BehaviorStepOperator::Subtract, Operator::Subtract),
    (BehaviorStepOperator::MultiplyBy, Operator::MultiplyBy),
    (BehaviorStepOperator::DivideBy, Operator::DivideBy),
    (BehaviorStepOperator::AtLeast, Operator::AtLeast),
    (BehaviorStepOperator::AtMost, Operator::AtMost),
    (BehaviorStepOperator::SetRandom, Operator::SetRandom),
    (BehaviorStepOperator::AddRandom, Operator::AddRandom),
    (BehaviorStepOperator::Toggle, Operator::Toggle),
    (BehaviorStepOperator::Prefix, Operator::Prefix),
    (BehaviorStepOperator::Suffix, Operator::Suffix),
    (BehaviorStepOperator::Replace, Operator::Replace),
];

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "PlanBehaviorMassEdit")]
struct MakePlan {
    view: u32,
    /// Of what was found.
    found: u32,
    /// At least one.
    steps: Vec<BehaviorEditStep>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
struct BehaviorEditStep {
    /// Without `m_`.
    field: String,
    operator: BehaviorStepOperator,
    value: String,
    /// The end of a range, or what a text is replaced with.
    value2: String,
}

impl BehaviorEditStep {
    fn step(&self) -> EditStep {
        let operator = OPERATORS.iter().find(|(own, _)| *own == self.operator).map(|(_, operator)| *operator);
        EditStep {
            field: self.field.clone(),
            operator: operator.unwrap_or_default(),
            value: self.value.trim().to_owned(),
            value2: self.value2.clone(),
        }
    }
}

/// What the steps do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
struct BehaviorMassEditPlan {
    id: u32,
    changes: usize,
    objects: usize,
    files: usize,
    /// How many objects stay as they are.
    unchanged: usize,
    /// How many changes are to fields that a variable drives, so that the game doesn't use their value.
    bound: usize,
    /// How many objects a step can't be done to, which are left out.
    skipped: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
struct BehaviorMassEdited {
    objects: usize,
    files: usize,
}

#[derive(Debug, Default)]
pub(super) struct Plan {
    changes: Vec<Change>,
    /// The objects that are left out, by the reason.
    skips: IndexMap<String, Vec<usize>>,
    unchanged: usize,
}

#[derive(Debug)]
struct Change {
    /// Its place in what was found.
    found: usize,
    place: Place,
    new: Value,
    field: &'static str,
    /// The value before and after it.
    text: String,
    is_bound: bool,
}

/// The game uses it for itself.
const HIDDEN: &str = "userData";

/// The fields of a class that have a value of their own, in the order of C#. `None` stands for a type that no step can change.
fn fields_of(class: Type<'static>) -> impl Iterator<Item = (&'static str, Type<'static>, FieldType)> {
    let class = class_of(class);
    class.fields.iter().filter_map(|field| {
        let field = &class.ty.fields()[*field];
        let ty = class.ty.field_type(field);
        let is_plain = matches!(ty.kind(), TypeKind::Bool | TypeKind::Int | TypeKind::Float | TypeKind::String);
        let plain = type_of(ty).filter(|_| is_plain || ty.kind() == TypeKind::Array)?;
        (*field.name != *HIDDEN).then_some((&*field.name, ty, plain))
    })
}

fn fields(project: &Project, view: u32) -> Result<Option<Vec<BehaviorEditField>>> {
    let Ok(found) = fresh(project, view, tools(project, view)?.mass_edit.found.as_ref(), STALE) else {
        return Ok(None);
    };
    let docs = project.parts.get::<HavokDocs>()?;
    let mut fields: IndexMap<&str, (FieldType, usize)> = IndexMap::new();
    for one in &found.matches {
        let record = one.object.record(docs.get(found.files[one.file].doc)?.document());
        for (name, _, ty) in record.into_iter().flat_map(|record| fields_of(record.ty())) {
            fields.entry(name).or_insert_with(|| (ty, 0)).1 += 1;
        }
    }
    let field = |(name, (ty, count)): (&str, (FieldType, usize))| {
        let kind = FieldKind::of(&ty);
        let can = |(_, operator): &&(_, Operator)| Operator::of(kind).contains(operator);
        let operators = OPERATORS.iter().filter(can).map(|(own, _)| *own);
        let options = match &ty {
            FieldType::Enum(names) => names.options.iter().map(|option| option.name.to_string()).collect(),
            _ => Vec::new(),
        };
        BehaviorEditField {
            name: name.to_owned(),
            ty: type_name(&ty).to_owned(),
            count,
            kind: BehaviorFieldKind::of(kind),
            operators: if kind == FieldKind::Unsupported { Vec::new() } else { operators.collect() },
            options,
        }
    };
    Ok(Some(fields.into_iter().map(field).collect()))
}

fn make_plan(project: &mut Project, args: MakePlan) -> Result<BehaviorMassEditPlan> {
    let MakePlan { view, found: id, steps } = args;
    let steps: Vec<_> = steps.iter().map(BehaviorEditStep::step).collect();
    let found = tools(project, view)?.mass_edit.found.as_ref().filter(|found| found.id() == id);
    let (plan, info) = {
        let found = fresh(project, view, found, STALE)?;
        let plan = plan(project, found, &steps)?;
        let changed =
            || plan.changes.chunk_by(|a, b| a.found == b.found).map(|changes| &found.matches[changes[0].found]);
        let info = BehaviorMassEditPlan {
            id: 0,
            changes: plan.changes.len(),
            objects: changed().count(),
            files: Found::count_files(changed()),
            unchanged: plan.unchanged,
            bound: plan.changes.iter().filter(|change| change.is_bound).count(),
            skipped: plan.skips.values().map(Vec::len).sum(),
        };
        (plan, info)
    };
    let id = project.new_id();
    tools_mut(project, view)?.mass_edit.plan = Some((id, Arc::new(plan)));
    Ok(BehaviorMassEditPlan { id, ..info })
}

/// An object is changed by all steps, or by none if one of them can't be done.
fn plan(project: &Project, found: &Found, steps: &[EditStep]) -> Result<Plan> {
    let words = project.shared.get::<Localization>();
    let reasons = words.clone();
    let reasons: Text = Arc::new(move |key, args| {
        let args: Vec<_> = args.iter().map(|arg| arg as &dyn Argument).collect();
        reasons.format(key, &args)
    });
    let docs = project.parts.get::<HavokDocs>()?;
    let mut plan = Plan::default();
    // Drawn once, so that the values that are shown are those that are set
    let mut random = Random::new();
    for matches in (0..found.matches.len()).collect::<Vec<_>>().chunk_by(|a, b| {
        let file = |at: &usize| found.matches[*at].file;
        file(a) == file(b)
    }) {
        let doc = docs.get(found.files[found.matches[matches[0]].file].doc)?;
        let symbols = Symbols::of(doc).ok_or_else(gone)?;
        let behavior = Behavior::new(doc.document(), &symbols);
        for at in matches {
            match changes(&behavior, &found.matches[*at], *at, steps, &mut random, &words, &reasons) {
                Ok(changes) if changes.is_empty() => plan.unchanged += 1,
                Ok(changes) => plan.changes.extend(changes),
                Err(reason) => plan.skips.entry(reason).or_default().push(*at),
            }
        }
    }
    Ok(plan)
}

/// What the steps do to an object, or why they can't be done.
fn changes(
    behavior: &Behavior,
    one: &Match,
    at: usize,
    steps: &[EditStep],
    random: &mut Random,
    words: &Localization,
    reasons: &Text,
) -> std::result::Result<Vec<Change>, String> {
    struct Changed {
        place: Place,
        havok: Type<'static>,
        ty: FieldType,
        old: Value,
        before: Plain,
        after: Plain,
    }
    let document = behavior.document;
    let class = behavior.record(&one.object).map(|record| record.ty());
    let mut changed: IndexMap<&'static str, Changed> = IndexMap::new();
    for step in steps {
        let no_field = || words.format("HAVOK_MassEdit_Skip_No_Field", &[&format!("m_{}", step.field)]);
        let field = class.and_then(|class| fields_of(class).find(|(name, ..)| *name == step.field));
        let (name, havok, ty) = field.ok_or_else(no_field)?;
        if !changed.contains_key(name) {
            let place = one.object.field(document, name).ok_or_else(no_field)?;
            let old = place.value(document).ok_or_else(no_field)?;
            let before = read(havok, &ty, &old).ok_or_else(no_field)?;
            changed.insert(name, Changed { place, havok, ty, old, after: before.clone(), before });
        }
        let field = &mut changed[name];
        field.after = step.apply(&field.ty, &field.after, random).map_err(|reason| reason.text(reasons))?;
    }
    changed.retain(|_, field| field.before != field.after);
    if changed.is_empty() {
        return Ok(Vec::new());
    }
    let bound: Vec<_> = behavior.own_bindings(&one.object).collect();
    let change = |(field, changed): (&'static str, Changed)| {
        let Changed { place, havok, ty, old, before, after } = changed;
        let new = write(havok, &old, &after);
        let new = new.ok_or_else(|| words.format("MAP_MassEditTool_Skip_Out_Of_Range", &[&type_name(&ty)]))?;
        let is_bound = bound.iter().any(|binding| same(behavior.text(binding, "memberPath"), field));
        let text = format!("{} -> {}", shown_value(&before), shown_value(&after));
        Ok(Change { found: at, place, new, field, text, is_bound })
    };
    changed.into_iter().map(change).collect()
}

/// One step for all files.
fn apply(project: &mut Project, args: ApplyPlan) -> Result<BehaviorMassEdited> {
    project.take_back()?;
    let stale = || AppError::conflict(text(project, STALE, &[]));
    let (found, plan) = tools(project, args.view)?.mass_edit.planned(args.plan).ok_or_else(stale)?;
    let found = fresh(project, args.view, Some(found), STALE)?;
    let docs = project.parts.get::<HavokDocs>()?;
    let file = |change: &Change| found.matches[change.found].file;
    let mut action: Option<HavokAction> = None;
    for changes in plan.changes.chunk_by(|a, b| file(a) == file(b)) {
        let doc = docs.get(found.files[file(&changes[0])].doc)?;
        let mut draft = doc.draft();
        changes.iter().try_for_each(|change| draft.set(&change.place, change.new.clone()))?;
        let edits = draft.finish()?;
        let title = || Description::new(text(project, "HAVOK_MassEdit_Header", &[]));
        action = Some(match action {
            Some(action) => action.and(doc.id, edits),
            None => HavokAction::new(title(), doc.id, edits),
        });
    }
    let changed = || plan.changes.iter().map(|change| &found.matches[change.found]);
    let objects = plan.changes.iter().map(|change| change.found).collect::<HashSet<_>>().len();
    let done = BehaviorMassEdited { objects, files: Found::count_files(changed()) };
    let Some(action) = action else { return Err(AppError::refused(text(project, STALE, &[]))) };
    let counts = [done.objects, done.files].map(|count| count.to_string());
    // The third number is that of objects that changed since: here none is changed then
    let log = text(project, "HAVOK_MassEdit_Applied_Log", &[&counts[0], &counts[1], "0"]);
    project.execute(history(args.view), Box::new(action))?;
    tracing::info!("{log}");
    Ok(done)
}

fn planned(project: &Project, of: &Listed) -> Result<Option<(Arc<Found>, Arc<Plan>)>> {
    let planned = tools(project, of.view)?.mass_edit.planned(of.id);
    Ok(planned.map(|(found, plan)| (found.clone(), plan.clone())))
}

/// `{ view, id, text, exact }`. The cell is what changes.
struct Changes;

fn label(found: &Found, change: &Change, words: &Localization) -> String {
    let object = found.label(&found.matches[change.found]);
    let text = format!("{object}  m_{}: {}", change.field, change.text);
    if change.is_bound {
        format!("{text}  {}", words.get("HAVOK_MassEdit_Change_Bound"))
    } else {
        text
    }
}

impl ListSource for Changes {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let of: Listed = args(of)?;
        let words = project.shared.get::<Localization>();
        let Some((found, plan)) = planned(project, &of)? else { return Ok(ListContent::default()) };
        let label = |at: usize| label(&found, &plan.changes[at], &words);
        Ok(filtered(plan.changes.len(), &of.text, of.exact, label))
    }

    fn rows(&self, project: &Project, of: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let words = project.shared.get::<Localization>();
        let planned = planned(project, &args(of)?)?;
        let line = |id: &u32| {
            let change = planned.as_ref().and_then(|(found, plan)| Some((found, plan.changes.get(*id as usize)?)));
            change.map_or_else(
                || ListRow::gone(*id),
                |(found, change)| ListRow::new(*id, vec![label(found, change, &words)]),
            )
        };
        Ok(rows.iter().map(line).collect())
    }

    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let of: Listed = args(of)?;
        let row = clicked(&selection).zip(planned(project, &of)?);
        let Some((found, at)) = row.and_then(|(row, (found, plan))| Some((found, plan.changes.get(row)?.found))) else {
            return Ok(());
        };
        show_match(project, of.view, &found, at)
    }
}

/// `{ view, id, open }`, with the ids of the reasons whose objects are listed. The cell is the reason with the number of objects,
/// or an object, or how many more there are.
struct Skips;

#[derive(Debug, Clone, Deserialize)]
struct SkipArgs {
    #[serde(flatten)]
    listed: Listed,
    #[serde(default)]
    open: HashSet<u32>,
}

/// So many objects are listed below a reason.
const SKIPS: usize = 200;

/// The rows of a reason: itself, the objects, and the one that says how many more there are.
enum Skip<'a> {
    Reason(&'a str, usize),
    Object(usize),
    More(usize),
}

/// The ids of a reason and what is below it are one after the other.
const PER_REASON: u32 = SKIPS as u32 + 2;

fn skip(plan: &Plan, id: u32) -> Option<Skip<'_>> {
    let (reason, objects) = plan.skips.get_index((id / PER_REASON) as usize)?;
    match (id % PER_REASON) as usize {
        0 => Some(Skip::Reason(reason, objects.len())),
        at if at <= SKIPS => objects.get(at - 1).map(|found| Skip::Object(*found)),
        _ => objects.len().checked_sub(SKIPS).filter(|more| *more > 0).map(Skip::More),
    }
}

impl ListSource for Skips {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let of: SkipArgs = args(of)?;
        let Some((_, plan)) = planned(project, &of.listed)? else { return Ok(ListContent::default()) };
        let mut rows = Vec::new();
        for reason in (0..plan.skips.len() as u32).map(|index| index * PER_REASON) {
            rows.push(reason);
            if of.open.contains(&reason) {
                rows.extend((reason + 1..reason + PER_REASON).filter(|id| skip(&plan, *id).is_some()));
            }
        }
        Ok(ListContent { rows, docs: Vec::new() })
    }

    fn rows(&self, project: &Project, of: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let of: SkipArgs = args(of)?;
        let words = project.shared.get::<Localization>();
        let planned = planned(project, &of.listed)?;
        let line = |id: &u32| match planned.as_ref().and_then(|(found, plan)| Some((found, skip(plan, *id)?))) {
            Some((_, Skip::Reason(reason, count))) => {
                let open = Some(of.open.contains(id));
                ListRow { open, ..ListRow::new(*id, vec![format!("{reason} ({count})")]) }
            }
            Some((found, Skip::Object(at))) => {
                ListRow { depth: 1, ..ListRow::new(*id, vec![found.label(&found.matches[at])]) }
            }
            Some((_, Skip::More(count))) => {
                let more = words.format("MAP_MassEditTool_Changes_Skipped_More", &[&count]);
                ListRow { depth: 1, ..ListRow::new(*id, vec![more]) }
            }
            None => ListRow::gone(*id),
        };
        Ok(rows.iter().map(line).collect())
    }

    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let of: SkipArgs = args(of)?;
        let Some((row, (found, plan))) = clicked(&selection).zip(planned(project, &of.listed)?) else { return Ok(()) };
        match skip(&plan, row as u32) {
            Some(Skip::Object(at)) => show_match(project, of.listed.view, &found, at),
            _ => Ok(()),
        }
    }
}
