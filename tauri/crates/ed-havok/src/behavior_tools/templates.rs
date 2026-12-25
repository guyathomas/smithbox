//! Templates (`HavokBehaviorTemplatesTool.cs`): adds a category of clips, or states that are copies of another, by a file that
//! says how. What would be added is planned again for each change of the inputs, and once more when it is applied.

use std::collections::HashSet;

use sb_contract::{AppError, Project, Registry, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::history;
use crate::bank::file_name;
use crate::behavior_core::{Behavior, CharacterAnimations};
use crate::behavior_ops::{
    AnimationName, BehaviorTemplate, CategoryAnimations, CategoryInputs, CategoryRow, CategoryStatus, StateInputs,
    StateRow, TemplateNumber, TemplateState,
};
use crate::behavior_ui::{act, animations, Made, OfBehaviorView, Shown};
use crate::doc_model::{gone, Place};
use crate::editor_ui::{text, HavokViews};

pub(super) fn register(r: &mut Registry) {
    r.task("behavior/templates/load", |cx, args: OfBehaviorView| load(&cx, args.view));
    r.query("behavior/template/plan", plan);
    r.task("behavior/template/apply", |cx, args: UseTemplate| apply(&cx, &args));
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct BehaviorTemplates {
    templates: Vec<BehaviorTemplateInfo>,
    /// Which files can't be used, and why.
    errors: Vec<String>,
    /// Where the app and the project have theirs.
    app_folder: String,
    project_folder: String,
}

/// What the user can choose for a template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct BehaviorTemplateInfo {
    name: String,
    description: String,
    is_from_project: bool,
    /// Whether it adds states, and not clips.
    is_state: bool,
    category: BehaviorTemplateNumber,
    /// -1 for none.
    reference: BehaviorTemplateNumber,
    /// Whether it does nothing without a reference.
    needs_reference: bool,
    groups: Vec<BehaviorTemplateGroup>,
    first: BehaviorTemplateNumber,
    count: BehaviorTemplateNumber,
    step: BehaviorTemplateNumber,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
struct BehaviorTemplateNumber {
    value: i32,
    min: i32,
    max: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct BehaviorTemplateGroup {
    name: String,
    description: String,
    is_default: bool,
    /// The first ones, for a tip.
    ids: String,
    count: usize,
}

/// So many ids of a group are named.
const IDS: usize = 24;

/// Which template is used on the file that the view shows, and with what.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "UseBehaviorTemplate")]
struct UseTemplate {
    view: u32,
    /// Its place in the list that was loaded last.
    template: usize,
    inputs: TemplateInputs,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "BehaviorTemplateInputs")]
struct TemplateInputs {
    category: i32,
    reference: i32,
    /// Takes the animations of the reference, and not those of the groups.
    from_reference: bool,
    groups: Vec<usize>,
    first: i32,
    count: i32,
    step: i32,
    /// The name of the state that is copied. Without one, or when it isn't there any more, that is the one that suits best.
    state: Option<String>,
    /// The animations of the rows that the user left out.
    excluded: HashSet<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct BehaviorTemplatePlan {
    /// The file, when the template is for another one.
    other_file: Option<BehaviorTemplateFile>,
    what: BehaviorTemplateRows,
    /// How many clips or states are added.
    adds: usize,
    /// What to do afterwards.
    notes: Vec<String>,
    /// What the scripts need for the new states.
    snippet: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
struct BehaviorTemplateFile {
    wanted: String,
    shown: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
enum BehaviorTemplateRows {
    Clips {
        /// `a650`
        category: String,
        reference: String,
        /// How many clips the selectors have of each.
        in_use: usize,
        reference_in_use: usize,
        rows: Vec<BehaviorTemplateClip>,
    },
    States {
        category: String,
        /// Those that can be copied, and which one is.
        states: Vec<BehaviorTemplateState>,
        state: usize,
        rows: Vec<BehaviorTemplateNewState>,
    },
    /// The file has no such state machine.
    NoMachine { machine: String },
    /// The machine has no state that can be copied.
    NoState { machine: String, pattern: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct BehaviorTemplateClip {
    animation: i32,
    name: String,
    /// The group that it is of.
    group: String,
    status: CategoryStatus,
    targets: Vec<BehaviorTemplateTarget>,
    is_included: bool,
    /// Whether the character has no file with the animation.
    is_missing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct BehaviorTemplateTarget {
    selector: String,
    offset_type: String,
    has_clip: bool,
    /// The animation of the clip that the new one is a copy of.
    copy_of: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct BehaviorTemplateState {
    name: String,
    /// `a000, a001`
    categories: String,
    events: String,
    /// Whether it has a clip of the category.
    has_category: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct BehaviorTemplateNewState {
    animation: i32,
    name: String,
    animation_name: String,
    /// With `=` before those that the file has, and `+` before the others.
    events: String,
    exists: bool,
    users: usize,
    is_included: bool,
    is_missing: bool,
}

fn load(cx: &TaskContext, view: u32) -> Result<BehaviorTemplates> {
    let model = cx.read(|project| Ok(project.parts.get::<ProjectModel>()?.clone()))?;
    let (templates, errors) = BehaviorTemplate::load_all(&model, &cx.shared().get::<Localization>());
    for error in &errors {
        tracing::error!("{error}");
    }
    let last = AnimationName::last_category(model.descriptor.project_type) as i32;
    let [app_folder, project_folder] = BehaviorTemplate::folders(&model).map(|folder| folder.display().to_string());
    let infos = templates.iter().map(|template| info(template, last)).collect();
    cx.edit(|project| {
        project.parts.get_mut::<HavokViews>()?.get_mut(history(view))?.tools.templates = templates.into();
        Ok(())
    })?;
    Ok(BehaviorTemplates { templates: infos, errors, app_folder, project_folder })
}

impl BehaviorTemplateNumber {
    /// As `Math.Clamp`, but the limits of a file can be the wrong way round.
    fn new(number: &TemplateNumber) -> Self {
        let max = number.max.max(number.min);
        Self { value: number.default, min: number.min, max }.within()
    }

    fn within(self) -> Self {
        Self { value: self.clamp(self.value), ..self }
    }

    fn clamp(&self, value: i32) -> i32 {
        value.clamp(self.min, self.max)
    }

    fn category(number: &TemplateNumber, last: i32) -> Self {
        let min = number.min.clamp(0, last);
        Self { value: number.default, min, max: number.max.clamp(min, last) }.within()
    }

    fn reference(number: &TemplateNumber, last: i32) -> Self {
        Self { value: number.default, min: if number.required { 0 } else { -1 }, max: last }.within()
    }
}

fn info(template: &BehaviorTemplate, last: i32) -> BehaviorTemplateInfo {
    let group = |group: &crate::behavior_ops::TemplateGroup| {
        let mut ids: Vec<_> = group.ids.iter().take(IDS).map(i64::to_string).collect();
        if group.ids.len() > IDS {
            ids.push("...".to_owned());
        }
        BehaviorTemplateGroup {
            name: group.name.clone(),
            description: group.description.clone(),
            is_default: group.default,
            ids: ids.join(", "),
            count: group.ids.len(),
        }
    };
    BehaviorTemplateInfo {
        name: template.name.clone(),
        description: template.description.clone(),
        is_from_project: template.is_from_project,
        is_state: template.is_state(),
        category: BehaviorTemplateNumber::category(&template.category, last),
        reference: BehaviorTemplateNumber::reference(&template.reference, last),
        needs_reference: template.reference.required,
        groups: template.groups.iter().map(group).collect(),
        first: BehaviorTemplateNumber::new(&template.id),
        count: BehaviorTemplateNumber::new(&template.count),
        step: BehaviorTemplateNumber::new(&template.step),
    }
}

/// What a template adds with some inputs.
enum Rows {
    Clips(Vec<CategoryRow>),
    States { states: Vec<TemplateState>, state: usize, rows: Vec<StateRow> },
    NoMachine,
    NoState,
}

struct Planned {
    /// Within their limits.
    category: i64,
    reference: Option<i64>,
    rows: Rows,
}

fn template(project: &Project, args: &UseTemplate) -> Result<BehaviorTemplate> {
    let templates = &project.parts.get::<HavokViews>()?.get(history(args.view))?.tools.templates;
    templates.get(args.template).cloned().ok_or_else(gone)
}

fn plan_rows(shown: &Shown, template: &BehaviorTemplate, inputs: &TemplateInputs) -> Result<Planned> {
    let (game, behavior) = (shown.game()?, shown.behavior());
    let info = info(template, AnimationName::last_category(game) as i32);
    let category = i64::from(info.category.clamp(inputs.category));
    let reference = Some(i64::from(info.reference.clamp(inputs.reference))).filter(|reference| *reference >= 0);
    let is_left_out = |animation: i64| i32::try_from(animation).is_ok_and(|id| inputs.excluded.contains(&id));
    let rows = if template.is_state() {
        plan_states(
            &behavior,
            template,
            |machine, state| {
                let count = info.count.clamp(inputs.count);
                let (first, step) = (info.first.clamp(inputs.first), info.step.clamp(inputs.step));
                let mut rows =
                    behavior.plan_states(game, machine, state, &StateInputs { first, count, step, category });
                for row in &mut rows {
                    row.include &= !is_left_out(row.animation);
                }
                rows
            },
            category,
            inputs.state.as_deref(),
        )
    } else {
        let is_reference =
            reference.is_some() && (inputs.from_reference || template.reference.required || template.groups.is_empty());
        let animations = if is_reference {
            CategoryAnimations::Reference
        } else {
            CategoryAnimations::Groups(inputs.groups.clone())
        };
        let mut rows = behavior.plan_category(game, template, &CategoryInputs { category, reference, animations });
        for row in &mut rows {
            row.include &= !is_left_out(row.animation);
        }
        Rows::Clips(rows)
    };
    Ok(Planned { category, reference, rows })
}

fn plan_states(
    behavior: &Behavior,
    template: &BehaviorTemplate,
    plan: impl FnOnce(&Place, &TemplateState) -> Vec<StateRow>,
    category: i64,
    wanted: Option<&str>,
) -> Rows {
    let Some(machine) = behavior.find_machine(&template.state_machine) else { return Rows::NoMachine };
    let states = behavior.template_states(template, machine);
    let named = states.iter().find(|state| Some(&*state.name) == wanted);
    let Some(state) = named.or_else(|| TemplateState::usual(&states, category)) else { return Rows::NoState };
    let rows = plan(machine, state);
    let state = states.iter().position(|other| std::ptr::eq(other, state)).unwrap_or(0);
    Rows::States { states, state, rows }
}

impl Planned {
    fn adds(&self) -> usize {
        match &self.rows {
            Rows::Clips(rows) => rows.iter().map(|row| row.adds().count()).sum(),
            Rows::States { rows, .. } => rows.iter().filter(|row| row.is_added()).count(),
            Rows::NoMachine | Rows::NoState => 0,
        }
    }

    fn new_states(&self) -> impl Iterator<Item = &StateRow> {
        let rows = match &self.rows {
            Rows::States { rows, .. } => rows.as_slice(),
            _ => &[],
        };
        rows.iter().filter(|row| row.is_added())
    }

    fn notes(&self, template: &BehaviorTemplate) -> Vec<String> {
        let ids: Vec<_> = self.new_states().map(|row| row.animation.to_string()).collect();
        let (category, reference) = (self.category.to_string(), self.reference.unwrap_or(-1).to_string());
        let fill = |note: &String| {
            note.replace("{Category}", &category).replace("{Reference}", &reference).replace("{Ids}", &ids.join(", "))
        };
        template.notes.iter().map(fill).collect()
    }

    fn snippet(&self, template: &BehaviorTemplate) -> String {
        if template.snippet.trim().is_empty() {
            return String::new();
        }
        let of =
            |row: &StateRow| template.snippet.replace("{Id}", &row.animation.to_string()).replace("{State}", &row.name);
        self.new_states().map(of).collect::<Vec<_>>().join("\n")
    }
}

/// `None` when no behavior is shown.
fn plan(project: &Project, args: UseTemplate) -> Result<Option<BehaviorTemplatePlan>> {
    let Some(shown) = Shown::of(project, args.view)? else { return Ok(None) };
    let template = template(project, &args)?;
    let planned = plan_rows(&shown, &template, &args.inputs)?;
    let (_, file) = project.parts.get::<crate::bank::HavokBank>()?.file(shown.file)?;
    let shown_file = file_name(&file.name);
    let wanted = file_name(&template.file);
    let wanted = wanted.rsplit_once('.').map_or(wanted, |(stem, _)| stem);
    let is_for_it = shown_file.to_uppercase().starts_with(&wanted.to_uppercase());
    Ok(Some(BehaviorTemplatePlan {
        other_file: (!is_for_it)
            .then(|| BehaviorTemplateFile { wanted: template.file.clone(), shown: shown_file.to_owned() }),
        adds: planned.adds(),
        notes: planned.notes(&template),
        snippet: planned.snippet(&template),
        what: rows(&shown, &template, planned)?,
    }))
}

fn rows(shown: &Shown, template: &BehaviorTemplate, planned: Planned) -> Result<BehaviorTemplateRows> {
    let (game, behavior, known) = (shown.game()?, shown.behavior(), animations(shown));
    let known = known.as_deref();
    let is_missing = |name: &str| known.is_some_and(|known: &CharacterAnimations| !known.has_file(name));
    let folder = |category| AnimationName::of(game, category).folder();
    let category = folder(planned.category);
    Ok(match planned.rows {
        Rows::NoMachine => BehaviorTemplateRows::NoMachine { machine: template.state_machine.clone() },
        Rows::NoState => BehaviorTemplateRows::NoState {
            machine: template.state_machine.clone(),
            pattern: template.template_match.clone(),
        },
        Rows::Clips(rows) => {
            let row = |row: CategoryRow| BehaviorTemplateClip {
                animation: row.animation as i32,
                is_missing: row.status == CategoryStatus::Add && is_missing(&row.name),
                name: row.name,
                group: row.group,
                status: row.status,
                targets: row
                    .targets
                    .iter()
                    .map(|target| BehaviorTemplateTarget {
                        selector: behavior.text(&target.selector, "name").to_owned(),
                        offset_type: target.offset_type.clone(),
                        has_clip: target.has_clip,
                        copy_of: target.template.as_ref().map(|clip| behavior.text(clip, "animationName").to_owned()),
                    })
                    .collect(),
                is_included: row.include,
            };
            let count = |category| behavior.count_category_clips(template, category);
            BehaviorTemplateRows::Clips {
                category,
                reference: planned.reference.map(folder).unwrap_or_default(),
                in_use: count(planned.category),
                reference_in_use: planned.reference.map_or(0, count),
                rows: rows.into_iter().map(row).collect(),
            }
        }
        Rows::States { states, state, rows } => {
            let row = |row: StateRow| {
                let mark = |event: &crate::behavior_ops::StateEvent| {
                    format!("{}{}", if event.exists { '=' } else { '+' }, event.name)
                };
                BehaviorTemplateNewState {
                    animation: row.animation as i32,
                    is_missing: !row.exists && is_missing(&row.animation_name),
                    name: row.name,
                    animation_name: row.animation_name,
                    events: row.events.iter().map(mark).collect::<Vec<_>>().join("  "),
                    exists: row.exists,
                    users: row.users,
                    is_included: row.include,
                }
            };
            let candidate = |state: TemplateState| BehaviorTemplateState {
                categories: state.categories.iter().copied().map(folder).collect::<Vec<_>>().join(", "),
                events: state.events.join(", "),
                has_category: state.categories.contains(&planned.category),
                name: state.name,
            };
            BehaviorTemplateRows::States {
                category,
                states: states.into_iter().map(candidate).collect(),
                state,
                rows: rows.into_iter().map(row).collect(),
            }
        }
    })
}

/// Tells what it added, or why there was nothing to add.
fn apply(cx: &TaskContext, args: &UseTemplate) -> Result<String> {
    let mut done = String::new();
    act(cx, args.view, "HAVOK_Templates_Header", |shown, edit| {
        let project = shown.project;
        let template = template(project, args)?;
        let planned = plan_rows(shown, &template, &args.inputs)?;
        let (added, key, what) = match &planned.rows {
            Rows::Clips(rows) => {
                let category = AnimationName::of(shown.game()?, planned.category).folder();
                (edit.add_category(rows, planned.category), "HAVOK_Templates_Done", category)
            }
            Rows::States { states, state, rows } => {
                let added = edit.add_states(&states[*state], rows, planned.category);
                (added, "HAVOK_Templates_Done_States", template.state_machine.clone())
            }
            Rows::NoMachine | Rows::NoState => return Err(gone()),
        };
        let mut reasons: Vec<&str> = Vec::new();
        for AppError { message, .. } in &added.errors {
            if !reasons.contains(&&**message) {
                reasons.push(message);
            }
        }
        for reason in reasons.iter().take(10) {
            tracing::error!("{reason}");
        }
        if added.count == 0 {
            let first = reasons.first().map(|reason| (*reason).to_owned());
            done = first.unwrap_or_else(|| text(project, "HAVOK_Templates_Nothing", &[]));
            return Ok(Made::Nothing);
        }
        let counts = [added.count, added.errors.len()].map(|count| count.to_string());
        done = text(project, key, &[&template.name, &counts[0], &what, &counts[1]]);
        tracing::info!("{done}");
        for note in planned.notes(&template) {
            tracing::info!("{}: {note}", template.name);
        }
        let snippet = planned.snippet(&template);
        if !snippet.is_empty() {
            tracing::info!("{}:\n{snippet}", template.name);
        }
        Ok(Made::Nothing)
    })?;
    Ok(done)
}
