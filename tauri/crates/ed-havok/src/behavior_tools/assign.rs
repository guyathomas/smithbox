//! Variable Assignment (`HavokVariableAssignmentTool.cs`, `HavokVariableAssignmentPlanner.cs`): binds a field of all objects that
//! were found to a variable, which is made in the files that don't have it.

use std::sync::Arc;

use indexmap::IndexMap;
use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{AppError, Description, ListRow, ListSource, Project, Registry, Result};
use sb_edit::Edit;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::find::{clicked, filtered, fresh, show_match, tools, tools_mut, Found, FoundFile, Listed};
use super::history;
use crate::behavior_core::{Behavior, Symbols};
use crate::behavior_ops::{BehaviorEdit, BindableMember, Context, VariableType};
use crate::behavior_ui::{OfBehaviorView, Shown};
use crate::doc_model::{Edits, HavokAction, HavokDocs, IndexRole};
use crate::editor_ui::{args, text};

const STALE: &str = "HAVOK_VarAssign_Matches_Data_Stale";

pub(super) fn register(r: &mut Registry) {
    r.query("behavior/assign/choices", |project, args: OfBehaviorView| choices(project, args.view));
    r.edit("behavior/assign/plan", |project, args: MakePlan| make_plan(project, args));
    r.edit("behavior/assign/apply", |project, args: ApplyPlan| apply(project, args));
    r.list("behavior/assign/rows", Arc::new(Rows));
}

/// What there is to choose from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
struct BehaviorAssignChoices {
    /// The fields that at least one of the objects has, in the order that they are found.
    members: Vec<BehaviorAssignMember>,
    /// Those of the file that is shown.
    variables: Vec<BehaviorAssignVariable>,
    /// The types that a new variable can have.
    types: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
struct BehaviorAssignMember {
    /// Without `m_`.
    name: String,
    /// `Single`
    ty: String,
    /// How many objects have it.
    count: usize,
    /// The type of variable that suits it.
    suggested: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
struct BehaviorAssignVariable {
    name: String,
    /// `VARIABLE_TYPE_REAL`
    ty: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "PlanBehaviorAssignment")]
struct MakePlan {
    view: u32,
    /// Of what was found.
    found: u32,
    settings: Settings,
}

#[derive(Debug, Clone, PartialEq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "BehaviorAssignSettings")]
struct Settings {
    variable: String,
    /// Of a new variable.
    ty: String,
    initial: f64,
    /// Whether files that don't have the variable get it.
    create: bool,
    member: String,
    /// What is bound to something else gets the variable instead.
    replace: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "ApplyBehaviorPlan")]
pub(super) struct ApplyPlan {
    pub view: u32,
    pub plan: u32,
}

/// What an assignment does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
struct BehaviorAssignPlan {
    id: u32,
    files: Vec<BehaviorAssignFile>,
    /// How many bindings are made or changed.
    changes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
struct BehaviorAssignFile {
    /// `c0000/c0000.hkx`
    label: String,
    /// What becomes of the variable there.
    variable: String,
    /// How many objects there are of each status.
    counts: String,
}

#[derive(Debug)]
pub(super) struct Plan {
    settings: Settings,
    files: Vec<FilePlan>,
    rows: Vec<Row>,
}

/// What a file has for the variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Variable {
    Exists(i32, VariableType),
    New(VariableType),
    Missing,
}

#[derive(Debug)]
struct FilePlan {
    /// Its place in what was found.
    file: usize,
    variable: Variable,
}

#[derive(Debug)]
struct Row {
    /// Its place in what was found.
    found: usize,
    status: Status,
    detail: String,
}

/// What an object gets. The texts have a key for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Bind,
    /// Another variable is replaced.
    Replace,
    Already,
    /// It is bound to something else.
    SkipBound,
    SkipNoMember,
    /// The file doesn't have the variable.
    SkipNoVariable,
    /// The type of the variable doesn't suit the field.
    SkipType,
}

impl Status {
    const ALL: [Self; 7] = [
        Self::Bind,
        Self::Replace,
        Self::Already,
        Self::SkipBound,
        Self::SkipNoMember,
        Self::SkipNoVariable,
        Self::SkipType,
    ];

    fn is_change(self) -> bool {
        matches!(self, Self::Bind | Self::Replace)
    }

    fn text(self, words: &Localization) -> String {
        words.get(&format!("HAVOK_VarAssign_Status_{self:?}")).to_owned()
    }
}

fn type_named(name: &str) -> Option<VariableType> {
    VariableType::ALL.into_iter().find(|ty| ty.to_string() == name)
}

fn suggested(member: &BindableMember) -> VariableType {
    let known = [VariableType::Real, VariableType::Quaternion, VariableType::Vector4];
    let suits = known.into_iter().find(|ty| member.suits(*ty));
    suits.unwrap_or(if member.type_name() == "Boolean" { VariableType::Bool } else { VariableType::Int32 })
}

/// What is known of a file that was found something in.
struct Opened<'a> {
    document: &'a sb_havok::HavokDocument,
    symbols: Arc<Symbols>,
}

impl<'a> Opened<'a> {
    fn all(project: &'a Project, found: &'a Found) -> Result<Vec<Self>> {
        let docs = project.parts.get::<HavokDocs>()?;
        let open = |file: &'a FoundFile| {
            let doc = docs.get(file.doc)?;
            let symbols = Symbols::of(doc).ok_or_else(crate::doc_model::gone)?;
            Ok(Self { document: doc.document(), symbols })
        };
        found.files.iter().map(open).collect()
    }

    fn behavior(&self) -> Behavior<'_> {
        Behavior::new(self.document, &self.symbols)
    }
}

/// `None` when nothing was looked for, or what was found isn't so any more.
fn choices(project: &Project, view: u32) -> Result<Option<BehaviorAssignChoices>> {
    let Ok(found) = fresh(project, view, tools(project, view)?.assign.found.as_ref(), STALE) else { return Ok(None) };
    let files = Opened::all(project, found)?;
    let mut members: IndexMap<&str, (BindableMember, usize)> = IndexMap::new();
    for one in &found.matches {
        for member in files[one.file].behavior().bindable_members(&one.object) {
            members.entry(member.name).or_insert((member, 0)).1 += 1;
        }
    }
    let member = |(member, count): &(BindableMember, usize)| BehaviorAssignMember {
        name: member.name.to_owned(),
        ty: member.type_name().to_owned(),
        count: *count,
        suggested: suggested(member).to_string(),
    };
    let mut variables = Vec::new();
    if let Some(shown) = Shown::of(project, view)? {
        let behavior = shown.behavior();
        let names = behavior.names(IndexRole::Variable);
        let named = names.into_iter().flat_map(|names| (0..).zip(names.iter()));
        variables.extend(named.map(|(index, name)| BehaviorAssignVariable {
            name: name.to_owned(),
            ty: behavior.variable_type(index).map(|ty| ty.to_string()).unwrap_or_default(),
        }));
    }
    let types = VariableType::ALL.iter().filter(|ty| **ty != VariableType::Pointer);
    Ok(Some(BehaviorAssignChoices {
        members: members.values().map(member).collect(),
        variables,
        types: types.map(VariableType::to_string).collect(),
    }))
}

/// Works out what would happen, for a variable with a name and a field.
fn make_plan(project: &mut Project, args: MakePlan) -> Result<BehaviorAssignPlan> {
    let MakePlan { view, found: id, settings } = args;
    let words = project.shared.get::<Localization>();
    let settings = Settings { variable: settings.variable.trim().to_owned(), ..settings };
    let found = tools(project, view)?.assign.found.as_ref().filter(|found| found.id() == id);
    let (plan, files) = {
        let found = fresh(project, view, found, STALE)?;
        let plan = plan(project, found, settings)?;
        let files = plan.files.iter().map(|file| info(&plan, file, found, &words)).collect();
        (plan, files)
    };
    let changes = plan.rows.iter().filter(|row| row.status.is_change()).count();
    let id = project.new_id();
    tools_mut(project, view)?.assign.plan = Some((id, Arc::new(plan)));
    Ok(BehaviorAssignPlan { id, files, changes })
}

fn info(plan: &Plan, file: &FilePlan, found: &Found, words: &Localization) -> BehaviorAssignFile {
    let name = &plan.settings.variable;
    let counts = Status::ALL.into_iter().filter_map(|status| {
        let rows = plan.rows.iter().filter(|row| row.status == status && found.matches[row.found].file == file.file);
        let count = rows.count();
        (count > 0).then(|| format!("{} {count}", status.text(words)))
    });
    BehaviorAssignFile {
        label: found.files[file.file].label.clone(),
        variable: match file.variable {
            Variable::New(ty) => words.format("HAVOK_VarAssign_Preview_Create", &[name, &ty.to_string()]),
            Variable::Exists(index, ty) => {
                words.format("HAVOK_VarAssign_Preview_Exists", &[name, &ty.to_string(), &index])
            }
            Variable::Missing => words.format("HAVOK_VarAssign_Preview_Missing", &[name]),
        },
        counts: counts.collect::<Vec<_>>().join("  ·  "),
    }
}

fn plan(project: &Project, found: &Found, settings: Settings) -> Result<Plan> {
    let opened = Opened::all(project, found)?;
    let (mut files, mut rows) = (Vec::new(), Vec::new());
    for matches in (0..found.matches.len()).collect::<Vec<_>>().chunk_by(|a, b| {
        let file = |at: &usize| found.matches[*at].file;
        file(a) == file(b)
    }) {
        let file = found.matches[matches[0]].file;
        let behavior = opened[file].behavior();
        let existing = behavior.find_variable(&settings.variable);
        let variable = match existing.and_then(|index| Some((index, behavior.variable_type(index)?))) {
            Some((index, ty)) => Variable::Exists(index, ty),
            None => match type_named(&settings.ty).filter(|_| settings.create && existing.is_none()) {
                Some(ty) => Variable::New(ty),
                None => Variable::Missing,
            },
        };
        let row = |at: &usize| {
            let (status, detail) = status(&behavior, &found.matches[*at].object, variable, &settings);
            Row { found: *at, status, detail }
        };
        rows.extend(matches.iter().map(row));
        files.push(FilePlan { file, variable });
    }
    Ok(Plan { settings, files, rows })
}

fn status(
    behavior: &Behavior,
    object: &crate::doc_model::Place,
    variable: Variable,
    settings: &Settings,
) -> (Status, String) {
    let Some(member) = behavior.bindable_members(object).find(|member| member.name == settings.member) else {
        return (Status::SkipNoMember, format!("m_{}", settings.member));
    };
    let (Variable::Exists(_, ty) | Variable::New(ty)) = variable else {
        return (Status::SkipNoVariable, settings.variable.clone());
    };
    if !member.suits(ty) {
        return (Status::SkipType, format!("{} / {ty}", member.type_name()));
    }
    let Some(binding) = behavior.own_binding(object, &member) else { return (Status::Bind, String::new()) };
    let index = behavior.int(&binding, "variableIndex");
    let is_property = behavior.is_character_property(&binding);
    if !is_property && matches!(variable, Variable::Exists(own, _) if own == index) {
        return (Status::Already, String::new());
    }
    let role = if is_property { IndexRole::CharacterProperty } else { IndexRole::Variable };
    let name = behavior.names(role).and_then(|names| names.get(index)).filter(|name| !name.is_empty());
    let current = name.map_or_else(|| format!("#{index}"), str::to_owned);
    (if settings.replace { Status::Replace } else { Status::SkipBound }, current)
}

/// What came of an assignment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
struct BehaviorAssigned {
    text: String,
    /// The bindings that couldn't be made, and why.
    errors: Vec<String>,
}

/// One step for all files.
fn apply(project: &mut Project, args: ApplyPlan) -> Result<BehaviorAssigned> {
    project.take_back()?;
    let stale = || AppError::conflict(text(project, STALE, &[]));
    let (found, plan) = tools(project, args.view)?.assign.planned(args.plan).ok_or_else(stale)?;
    let found = fresh(project, args.view, Some(found), STALE)?;
    let context = Context::of(project)?;
    let (mut errors, mut bindings, mut created) = (Vec::new(), 0, 0);
    let mut edits = Vec::new();
    for file in &plan.files {
        let of = &found.files[file.file];
        let (edit, wrong, changes) = edit_file(project, found, plan, file, &context)?;
        errors.extend(wrong.iter().map(|error| format!("{}: {error}", of.label)));
        if let Some(edit) = edit {
            bindings += changes - wrong.len().min(changes);
            created += usize::from(matches!(file.variable, Variable::New(_)));
            edits.push((of.doc, edit));
        }
    }
    let count = edits.len();
    let description = Description::new(text(project, "HAVOK_VarAssign_Header", &[]));
    let mut edits = edits.into_iter();
    let Some((doc, edit)) = edits.next() else {
        return Ok(BehaviorAssigned { text: text(project, "HAVOK_VarAssign_Applied_None", &[]), errors });
    };
    let first = HavokAction::new(description, doc, edit);
    let action = edits.fold(first, |action, (doc, edit)| action.and(doc, edit)).structural();
    let numbers = [bindings, count, created, errors.len()].map(|number| number.to_string());
    let [bindings, files, created, failed] = numbers.each_ref().map(String::as_str);
    let name = &plan.settings.variable;
    let done = text(project, "HAVOK_VarAssign_Applied", &[bindings, files, created, name, failed]);
    project.execute(history(args.view), Box::new(action))?;
    tracing::info!("{done}");
    for error in &errors {
        tracing::warn!("{error}");
    }
    Ok(BehaviorAssigned { text: done, errors })
}

/// The edit, what couldn't be done, and how many bindings were planned. A new variable that nothing would be bound to isn't made.
fn edit_file(
    project: &Project,
    found: &Found,
    plan: &Plan,
    file: &FilePlan,
    context: &Context,
) -> Result<(Option<Edits>, Vec<String>, usize)> {
    let rows = plan.rows.iter().filter(|row| row.status.is_change());
    let rows: Vec<_> = rows.map(|row| &found.matches[row.found]).filter(|one| one.file == file.file).collect();
    if rows.is_empty() {
        return Ok((None, Vec::new(), 0));
    }
    let Settings { variable: name, initial, member, .. } = &plan.settings;
    let doc = project.parts.get::<HavokDocs>()?.get(found.files[file.file].doc)?;
    let mut edit = BehaviorEdit::with(context.clone(), doc, None)?;
    let mut errors = Vec::new();
    let variable = match file.variable {
        Variable::Exists(index, _) => Some(index),
        Variable::New(ty) => {
            let made = edit.run(|op| op.add_variable(name, ty, *initial));
            made.map_err(|error| errors.push(error.message)).ok()
        }
        Variable::Missing => None,
    };
    for one in &rows {
        let label = found.label(one);
        let Some(variable) = variable else {
            errors.push(text(project, "HAVOK_VarAssign_Error_No_Variable", &[&label]));
            continue;
        };
        let object = edit.now(&one.object);
        let bound = edit.run(|op| {
            let object = object.ok_or_else(crate::doc_model::gone)?;
            let member = op.behavior.bindable_members(&object).find(|other| other.name == *member);
            let no_member = || context.words.format("HAVOK_VarAssign_Error_No_Member", &[&label, member_of(plan)]);
            op.bind_variable(&object, &member.ok_or_else(|| AppError::refused(no_member()))?, variable)
        });
        if let Err(error) = bound {
            errors.push(format!("{label}: {}", error.message));
        }
    }
    let is_new = matches!(file.variable, Variable::New(_));
    let edits = if is_new && errors.len() >= rows.len() { None } else { edit.edits()? };
    Ok((edits, errors, rows.len()))
}

fn member_of(plan: &Plan) -> &String {
    &plan.settings.member
}

/// `{ view, id, text, exact }`. Cells: the status, that with its detail, and the object.
struct Rows;

impl ListSource for Rows {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let of: Listed = args(of)?;
        let Some((found, plan)) = tools(project, of.view)?.assign.planned(of.id) else {
            return Ok(ListContent::default());
        };
        let label = |at: usize| found.label(&found.matches[plan.rows[at].found]);
        Ok(filtered(plan.rows.len(), &of.text, of.exact, label))
    }

    fn rows(&self, project: &Project, of: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let of: Listed = args(of)?;
        let words = project.shared.get::<Localization>();
        let planned = tools(project, of.view)?.assign.planned(of.id);
        let line = |id: &u32| {
            let found = planned.and_then(|(found, plan)| Some((found, plan.rows.get(*id as usize)?)));
            let Some((found, Row { found: at, status, detail })) = found else { return ListRow::gone(*id) };
            let text = status.text(&words);
            let text = if detail.is_empty() { format!("[{text}]") } else { format!("[{text}: {detail}]") };
            ListRow::new(*id, vec![format!("{status:?}"), text, found.label(&found.matches[*at])])
        };
        Ok(rows.iter().map(line).collect())
    }

    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let of: Listed = args(of)?;
        let planned = tools(project, of.view)?.assign.planned(of.id);
        let row = clicked(&selection).zip(planned);
        let Some((found, at)) = row.and_then(|(row, (found, plan))| Some((found.clone(), plan.rows.get(row)?.found)))
        else {
            return Ok(());
        };
        show_match(project, of.view, &found, at)
    }
}
