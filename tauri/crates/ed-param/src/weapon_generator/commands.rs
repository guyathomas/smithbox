//! What the tool shows, and its settings. A change of them is a task, because it writes their file.

use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::props::Choice;
use sb_contract::{AppError, DocId, Part, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_params::{parse_integer, DefType, Param};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::ProjectFiles;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::generate::{generate, selected, Generated, Plan};
use super::learn::learn;
use super::rules::split_fields;
use super::store::{ExistingRows, Group, Infusion, Rule, RuleOp, Settings, FILE};
use super::texts;
use crate::assets::ParamAssets;
use crate::bank::ParamBanks;
use crate::edit_core::OfView;
use crate::workflow_file::WorkflowFile;

pub(super) fn register(r: &mut Registry) {
    r.task("param/weapon-generator/load", |cx, (): ()| with_file(&cx, |_, _, _| Ok(())));
    r.task("param/weapon-generator/change", |cx, args: ChangeGenerator| {
        change(&cx, |project, settings| apply(project, settings, args.change)).map(|_| ())
    });
    r.task("param/weapon-generator/learn", |cx, (): ()| learn_rules(&cx));
    r.query("param/weapon-generator/panel", panel);
    r.query("param/weapon-generator/params", params);
    r.query("param/weapon-generator/fields", fields);
    r.edit("param/weapon-generator/generate", run);
}

/// The settings of the tool in a project. They aren't there before the page has asked for them to be loaded.
#[derive(Debug)]
struct WeaponGenerator {
    settings: Settings,
    is_loaded: bool,
    /// What the user has to know about the file.
    problem: Option<String>,
    /// Locked while it is read and written, but never by one who has the project locked.
    file: Arc<Mutex<WorkflowFile>>,
}

impl Part for WeaponGenerator {}

impl Default for WeaponGenerator {
    fn default() -> Self {
        let file = Arc::new(Mutex::new(WorkflowFile::new(FILE)));
        Self { settings: Settings::default(), is_loaded: false, problem: None, file }
    }
}

/// What the tool shows for a view. It changes with its `docs`, with the view and with the settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GeneratorPanel {
    /// Before that, `param/weapon-generator/load` has to be called.
    pub is_loaded: bool,
    /// What went wrong with the file of the settings, for the user.
    pub problem: Option<String>,
    /// The param to add rows to, and whether the project has it.
    pub param: String,
    pub has_param: bool,
    pub id_block: i32,
    /// Also the upgrades of a weapon, 1 to 99 behind it.
    pub upgrades: bool,
    pub existing: ExistingRows,
    /// Whether the param has titles in the primary language. Otherwise no texts can be made.
    pub has_texts: bool,
    pub texts: bool,
    pub other_texts: bool,
    pub overwrite_texts: bool,
    pub learn_stats: bool,
    pub stat_fields: String,
    pub group_fields: String,
    pub infusions: Vec<GeneratorInfusion>,
    /// What would be made of the selected rows. Null when the view shows another param.
    pub plan: Option<GeneratorPlan>,
    pub version: u32,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GeneratorInfusion {
    pub id: u32,
    pub enabled: bool,
    pub name: String,
    pub offset: i32,
    /// Patterns with `{name}` and `{infusion}`.
    pub row_name: String,
    pub title: String,
    pub rules: Vec<GeneratorRule>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GeneratorRule {
    pub id: u32,
    pub enabled: bool,
    /// Empty when none was chosen yet.
    pub field: String,
    pub op: RuleOp,
    pub value: String,
    pub sources: String,
    /// Empty for a rule with one value.
    pub group_field: String,
    pub groups: Vec<GeneratorGroup>,
    pub round: bool,
    /// For how many percent of the rows it was learned from it is right.
    pub fit: Option<u32>,
    /// The fields it names that the param doesn't have.
    pub unknown: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct GeneratorGroup {
    pub id: u32,
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub struct GeneratorPlan {
    /// New rows, and rows that are there already.
    pub create: usize,
    pub existing: usize,
    pub bases: usize,
    /// Selected rows that are no weapons by their ID.
    pub ignored: usize,
}

/// As C# shows it.
fn percent(share: f64) -> u32 {
    (share * 100.0).round_ties_even().clamp(0.0, 100.0) as u32
}

fn shown(param: Option<&Param>, infusion: &Infusion) -> GeneratorInfusion {
    let has = |field: &str| param.is_none_or(|param| param.column(field.trim()).is_some());
    let rule = |rule: &Rule| {
        let sources = split_fields(&rule.sources).filter(|_| rule.op == RuleOp::ScaleFrom);
        let named = [rule.field.as_str(), &rule.group_field].into_iter().chain(sources);
        GeneratorRule {
            id: rule.id,
            enabled: rule.enabled,
            field: rule.field.clone(),
            op: rule.op,
            value: rule.value.clone(),
            sources: rule.sources.clone(),
            group_field: rule.group_field.clone(),
            groups: rule
                .groups
                .iter()
                .map(|group| GeneratorGroup { id: group.id, key: group.key.clone(), value: group.value.clone() })
                .collect(),
            round: rule.round,
            fit: rule.accuracy.map(percent),
            unknown: named.filter(|field| !field.trim().is_empty() && !has(field)).map(str::to_owned).collect(),
        }
    };
    GeneratorInfusion {
        id: infusion.id,
        enabled: infusion.enabled,
        name: infusion.name.clone(),
        offset: infusion.offset,
        row_name: infusion.row_name.clone(),
        title: infusion.title.clone(),
        rules: infusion.rules.iter().map(rule).collect(),
    }
}

fn panel(project: &Project, args: OfView) -> Result<GeneratorPanel> {
    let mut panel = GeneratorPanel { version: project.version(), ..GeneratorPanel::default() };
    let Ok(generator) = project.parts.get::<WeaponGenerator>() else { return Ok(panel) };
    let settings = &generator.settings;
    let (doc, selected) = selected(project, settings, args.view)?;
    let param = doc.map(|doc| doc.param());
    panel.is_loaded = generator.is_loaded;
    panel.problem = generator.problem.clone();
    panel.param = settings.param.clone();
    panel.has_param = doc.is_some();
    panel.id_block = settings.id_block;
    panel.upgrades = settings.upgrades;
    panel.existing = settings.existing;
    panel.has_texts = texts::has_titles(project, &settings.param);
    panel.texts = settings.texts;
    panel.other_texts = settings.other_texts;
    panel.overwrite_texts = settings.overwrite_texts;
    panel.learn_stats = settings.learn_stats;
    panel.stat_fields = settings.stat_fields.clone();
    panel.group_fields = settings.group_fields.clone();
    panel.infusions = settings.infusions.iter().map(|infusion| shown(param, infusion)).collect();
    panel.plan = param.zip(selected).map(|(param, selected)| {
        let plan = Plan::new(param, settings, selected);
        let existing = plan.taken();
        GeneratorPlan { create: plan.rows.len() - existing, existing, bases: plan.bases, ignored: plan.ignored }
    });
    panel.docs = doc.map(|doc| doc.id).into_iter().collect();
    Ok(panel)
}

/// The names of the params to choose from.
fn params(project: &Project, (): ()) -> Result<Vec<String>> {
    let mut names: Vec<_> = project.parts.get::<ParamBanks>()?.primary.docs().map(|doc| doc.name.clone()).collect();
    names.sort_by_cached_key(|name| name.to_lowercase());
    Ok(names)
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "FieldsForGenerator")]
pub struct FieldsOf {
    pub param: String,
}

/// The fields of a param that a rule can be for, with the names that the community gave them. None without the param.
fn fields(project: &Project, args: FieldsOf) -> Result<Vec<Choice>> {
    let doc = project.parts.get::<ParamBanks>()?.primary.get(&args.param);
    let Some((def, assets)) =
        doc.and_then(|doc| doc.param().applied_paramdef()).zip(project.parts.get::<ParamAssets>().ok())
    else {
        return Ok(Vec::new());
    };
    let settings = project.shared.get::<sb_settings::Settings>();
    let language = &settings.param_editor.ParamEditor_Annotation_Language;
    let names = assets.param_annotation(&def.param_type, language);
    let choice = |field: &sb_params::Field| {
        let name = field.internal_name.clone();
        let own = names.and_then(|names| names.fields.get(&name)).map_or("", |names| names.name.trim());
        let label = if own.is_empty() || own == name { name.clone() } else { format!("{name} ({own})") };
        Choice { value: name, label }
    };
    Ok(def.fields.iter().filter(|field| field.display_type != DefType::Dummy8).map(choice).collect())
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ChangeGenerator {
    pub change: GeneratorChange,
}

/// What is left out stays. `infusion`, `rule` and `group` are their ids. New ones go to the end.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
pub enum GeneratorChange {
    Options(GeneratorOptions),
    AddInfusion,
    Infusion(InfusionChange),
    /// Changes places with the one above or below.
    MoveInfusion {
        infusion: u32,
        up: bool,
    },
    RemoveInfusion {
        infusion: u32,
    },
    ClearInfusions,
    AddRule {
        infusion: u32,
    },
    Rule(RuleChange),
    RemoveRule {
        rule: u32,
    },
    /// With the value of the rule.
    AddGroup {
        rule: u32,
    },
    Group(GroupChange),
    RemoveGroup {
        group: u32,
    },
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(optional_fields)]
pub struct GeneratorOptions {
    pub param: Option<String>,
    /// As it was typed.
    pub id_block: Option<String>,
    pub upgrades: Option<bool>,
    pub existing: Option<ExistingRows>,
    pub texts: Option<bool>,
    pub other_texts: Option<bool>,
    pub overwrite_texts: Option<bool>,
    pub learn_stats: Option<bool>,
    pub stat_fields: Option<String>,
    pub group_fields: Option<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(optional_fields)]
pub struct InfusionChange {
    pub infusion: u32,
    pub enabled: Option<bool>,
    pub name: Option<String>,
    /// As it was typed.
    pub offset: Option<String>,
    pub row_name: Option<String>,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(optional_fields)]
pub struct RuleChange {
    pub rule: u32,
    pub enabled: Option<bool>,
    pub field: Option<String>,
    pub op: Option<RuleOp>,
    pub value: Option<String>,
    pub sources: Option<String>,
    pub group_field: Option<String>,
    pub round: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(optional_fields)]
pub struct GroupChange {
    pub group: u32,
    pub key: Option<String>,
    pub value: Option<String>,
}

/// Whether there was another value.
fn set<T: PartialEq>(place: &mut T, new: Option<T>) -> bool {
    let new = new.filter(|new| new != place);
    let is_new = new.is_some();
    if let Some(new) = new {
        *place = new;
    }
    is_new
}

fn apply(project: &Project, settings: &mut Settings, change: GeneratorChange) -> Result<()> {
    let words = project.shared.get::<Localization>();
    let gone = || AppError::not_found(words.get("PARAM_WeaponGenerator_Gone"));
    let number = |text: Option<String>| -> Result<Option<i32>> {
        let limits = || words.format("PARAM_FieldInput_Invalid_Value_TT", &[&"Int32", &i32::MIN, &i32::MAX]);
        text.map(|text| parse_integer(&text).map_err(|_| AppError::invalid(limits()))).transpose()
    };
    let place = |settings: &Settings, id: u32| {
        settings.infusions.iter().position(|infusion| infusion.id == id).ok_or_else(gone)
    };
    let all_rules = |settings: &'_ mut Settings, id: u32| -> Result<(usize, usize)> {
        let of = |(at, infusion): (usize, &Infusion)| Some((at, infusion.rules.iter().position(|rule| rule.id == id)?));
        settings.infusions.iter().enumerate().find_map(of).ok_or_else(gone)
    };
    let group_place = |settings: &Settings, id: u32| -> Result<(usize, usize, usize)> {
        for (at, infusion) in settings.infusions.iter().enumerate() {
            for (rule_at, rule) in infusion.rules.iter().enumerate() {
                if let Some(group) = rule.groups.iter().position(|group| group.id == id) {
                    return Ok((at, rule_at, group));
                }
            }
        }
        Err(gone())
    };
    match change {
        GeneratorChange::Options(new) => {
            if let Some(block) = number(new.id_block)? {
                settings.id_block = block.max(1);
            }
            set(&mut settings.param, new.param);
            set(&mut settings.upgrades, new.upgrades);
            set(&mut settings.existing, new.existing);
            set(&mut settings.texts, new.texts);
            set(&mut settings.other_texts, new.other_texts);
            set(&mut settings.overwrite_texts, new.overwrite_texts);
            set(&mut settings.learn_stats, new.learn_stats);
            set(&mut settings.stat_fields, new.stat_fields);
            set(&mut settings.group_fields, new.group_fields);
        }
        GeneratorChange::AddInfusion => {
            let last = settings.infusions.iter().map(|infusion| infusion.offset).max().unwrap_or_default();
            let name = words.get("PARAM_WeaponGenerator_New_Infusion").to_owned();
            settings.infusions.push(Infusion { name, offset: last.saturating_add(100), ..Infusion::default() });
        }
        GeneratorChange::Infusion(new) => {
            let at = place(settings, new.infusion)?;
            let offset = number(new.offset)?;
            let infusion = &mut settings.infusions[at];
            set(&mut infusion.enabled, new.enabled);
            set(&mut infusion.name, new.name);
            set(&mut infusion.offset, offset);
            set(&mut infusion.row_name, new.row_name);
            set(&mut infusion.title, new.title);
        }
        GeneratorChange::MoveInfusion { infusion, up } => {
            let at = place(settings, infusion)?;
            let to = if up { at.checked_sub(1) } else { Some(at + 1).filter(|to| *to < settings.infusions.len()) };
            if let Some(to) = to {
                settings.infusions.swap(at, to);
            }
        }
        GeneratorChange::RemoveInfusion { infusion } => {
            settings.infusions.remove(place(settings, infusion)?);
        }
        GeneratorChange::ClearInfusions => settings.infusions.clear(),
        GeneratorChange::AddRule { infusion } => {
            let at = place(settings, infusion)?;
            settings.infusions[at].rules.push(Rule::default());
        }
        GeneratorChange::Rule(new) => {
            let (infusion, at) = all_rules(settings, new.rule)?;
            let rule = &mut settings.infusions[infusion].rules[at];
            set(&mut rule.enabled, new.enabled);
            let is_other = [
                set(&mut rule.field, new.field),
                set(&mut rule.op, new.op),
                set(&mut rule.value, new.value),
                set(&mut rule.sources, new.sources),
                set(&mut rule.group_field, new.group_field),
                set(&mut rule.round, new.round),
            ];
            if is_other.contains(&true) {
                rule.accuracy = None;
            }
        }
        GeneratorChange::RemoveRule { rule } => {
            let (infusion, at) = all_rules(settings, rule)?;
            settings.infusions[infusion].rules.remove(at);
        }
        GeneratorChange::AddGroup { rule } => {
            let (infusion, at) = all_rules(settings, rule)?;
            let rule = &mut settings.infusions[infusion].rules[at];
            rule.groups.push(Group::new(0, String::new(), rule.value.clone()));
        }
        GeneratorChange::Group(new) => {
            let (infusion, rule, at) = group_place(settings, new.group)?;
            let rule = &mut settings.infusions[infusion].rules[rule];
            let group = &mut rule.groups[at];
            if set(&mut group.key, new.key) | set(&mut group.value, new.value) {
                rule.accuracy = None;
            }
        }
        GeneratorChange::RemoveGroup { group } => {
            let (infusion, rule, at) = group_place(settings, group)?;
            let rule = &mut settings.infusions[infusion].rules[rule];
            rule.groups.remove(at);
            rule.accuracy = None;
        }
    }
    Ok(())
}

/// Does something with the file, one after the other. First reads it if it wasn't yet, or if another program wrote it since;
/// `act` is told about the latter.
fn with_file<R>(cx: &TaskContext, act: impl FnOnce(&ProjectFiles, &mut WorkflowFile, bool) -> Result<R>) -> Result<R> {
    let (files, file) = cx.edit(|project| {
        let files = project.parts.get::<ProjectModel>()?.files.clone();
        Ok((files, project.parts.get_or_default::<WeaponGenerator>().file.clone()))
    })?;
    let mut file = file.lock();
    let is_loaded = cx.read(|project| Ok(project.parts.get::<WeaponGenerator>()?.is_loaded))?;
    let has_changed = is_loaded && file.has_changed(&files)?;
    if !is_loaded || has_changed {
        let (mut settings, problem) = file.read(&files, Settings::read)?;
        let words = cx.shared().get::<Localization>();
        let problem = problem.map(|error| {
            let reason = [error.message, error.details.unwrap_or_default()].join(" ");
            words.format("PARAM_WeaponGenerator_File_Damaged", &[&FILE, &reason.trim()])
        });
        if let Some(problem) = &problem {
            tracing::warn!("{problem}");
        }
        cx.edit(|project| {
            settings.number(|| project.new_id());
            let generator = project.parts.get_mut::<WeaponGenerator>()?;
            generator.settings = settings;
            generator.is_loaded = true;
            generator.problem = problem;
            Ok(())
        })?;
    }
    act(&files, &mut file, has_changed)
}

/// Changes the settings and writes them. When that fails they are changed all the same, until the project is closed.
fn change<R>(cx: &TaskContext, change: impl FnOnce(&Project, &mut Settings) -> Result<R>) -> Result<R> {
    let cx = &cx.uncancellable();
    with_file(cx, |files, file, has_changed| {
        let words = cx.shared().get::<Localization>();
        if has_changed {
            return Err(AppError::conflict(words.get("PARAM_WeaponGenerator_File_Changed")));
        }
        let (settings, result) = cx.edit(|project| {
            let mut settings = project.parts.get::<WeaponGenerator>()?.settings.clone();
            let result = change(project, &mut settings)?;
            settings.number(|| project.new_id());
            project.parts.get_mut::<WeaponGenerator>()?.settings = settings.clone();
            Ok((settings, result))
        })?;
        let written = settings.to_json().and_then(|json| file.write(files, json)).map_err(|error| {
            let message = words.format("PARAM_WeaponGenerator_File_Not_Saved", &[&FILE, &error.message]);
            AppError { message, ..error }
        });
        cx.edit(|project| {
            let problem = written.as_ref().err().map(|error| error.message.clone());
            project.parts.get_mut::<WeaponGenerator>()?.problem = problem;
            Ok(())
        })?;
        written.map(|()| result)
    })
}

/// What was learned. The infusions are in the panel.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LearnedRules {
    /// None when no weapon of the param is infused. Then the settings stay as they were.
    pub infusions: usize,
    pub rules: usize,
    pub bases: usize,
    pub id_block: i32,
    /// Distances between IDs that too few weapons have to be an infusion.
    pub ignored: Vec<i32>,
}

fn learn_rules(cx: &TaskContext) -> Result<LearnedRules> {
    change(cx, |project, settings| {
        let words = project.shared.get::<Localization>();
        let missing = || AppError::not_found(words.format("PARAM_WeaponGenerator_Param_Missing", &[&settings.param]));
        let doc = project.parts.get::<ParamBanks>()?.primary.get(&settings.param).ok_or_else(missing)?;
        let titles = texts::all_titles(project, &settings.param);
        let title = |id: i32| titles.get(&id).cloned();
        let title = (!titles.is_empty()).then_some(&title as &dyn Fn(i32) -> Option<String>);
        let learned = learn(doc.param(), settings, title);
        let result = LearnedRules {
            infusions: learned.infusions.len(),
            rules: learned.infusions.iter().map(|infusion| infusion.rules.len()).sum(),
            bases: learned.bases,
            id_block: learned.id_block,
            ignored: learned.ignored,
        };
        if result.infusions > 0 {
            settings.id_block = learned.id_block;
            settings.infusions = learned.infusions;
        }
        Ok(result)
    })
}

/// What was made of the selected rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedRows {
    pub added: usize,
    pub overwritten: usize,
    pub bases: usize,
    /// Null when no texts were wanted.
    pub texts: Option<GeneratedTexts>,
    /// The rules that couldn't be applied. The other rules were.
    pub failures: Vec<RuleFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedTexts {
    /// The param has titles in the primary language.
    pub has_titles: bool,
    pub added: usize,
    pub changed: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct RuleFailure {
    pub infusion: String,
    pub field: String,
    pub reason: String,
    /// For how many rows.
    pub rows: usize,
}

fn run(project: &mut Project, args: OfView) -> Result<GeneratedRows> {
    project.take_back()?;
    let settings = project.parts.get::<WeaponGenerator>()?.settings.clone();
    let Generated { added, overwritten, bases, texts, failures } = generate(project, &settings, args.view)?;
    let words = project.shared.get::<Localization>();
    let failure = |((infusion, failure), rows): ((String, super::rules::Failure), usize)| {
        let reason = failure.reason.text(&words);
        let rule = format!("{infusion}: {}: {reason}", failure.field);
        tracing::warn!("{}", words.format("PARAM_WeaponGenerator_Rule_Error", &[&rule, &rows]));
        RuleFailure { infusion, field: failure.field, reason, rows }
    };
    let has_titles = texts.is_some();
    let (added_texts, changed) = texts.unwrap_or_default();
    Ok(GeneratedRows {
        added,
        overwritten,
        bases,
        texts: settings.texts.then_some(GeneratedTexts { has_titles, added: added_texts, changed }),
        failures: failures.into_iter().map(failure).collect(),
    })
}
