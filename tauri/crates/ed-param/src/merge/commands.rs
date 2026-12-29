use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use sb_contract::{AppError, Description, DocId, InFile, Part, Project, Registry, Result, TaskContext};
use sb_core::app_host::{descriptor, edit_descriptor, Projects};
use sb_edit::Edit;
use sb_project::project_model::names::is_safe_file_name;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::output::{self, Target};
use super::regulation::{self, Analysis, Source, SourceInfo};
use super::{Base, Conflict, Resolution, Strategy, Summary};
use crate::assets::ParamAssets;
use crate::bank::{version_text, ParamBanks};
use crate::delta_patcher::{folder, import_merged, ImportCounts, ImportPatch, ImportTarget};
use crate::edit_core::{is_table_param, HISTORY};

pub fn register(r: &mut Registry) {
    r.task("param/merge/sources", |cx, (): ()| sources(&cx));
    r.edit("param/merge/configure", configure);
    r.task("param/merge/analyse", |cx, args| analyse(&cx, args));
    r.query("param/merge/state", state);
    r.edit("param/merge/choose", choose);
    r.edit("param/merge/strategy", |project, args: StrategyOf| {
        let result = current_mut(project, args.id)?;
        Arc::make_mut(&mut result.data).plan.set_strategy(args.strategy);
        Ok(())
    });
    r.edit("param/merge/clear", |project, args: PlanId| {
        if project.parts.get::<Active>().is_ok_and(|a| a.id == args.id) {
            project.parts.remove::<Active>();
        }
        Ok(())
    });
    r.task("param/merge/import", |cx, args: PlanId| import(&cx, args.id));
    r.task("param/merge/review-export", |cx, args| review_export(&cx, args));
    r.task("param/merge/export", |cx, args| export(&cx, args));
}

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "ParamMergePlan")]
struct PlanId {
    id: u32,
}

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "ParamStrategyOf")]
struct StrategyOf {
    id: u32,
    strategy: Strategy,
}

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "ParamResolve")]
struct Resolve {
    id: u32,
    index: usize,
    resolution: Resolution,
}

#[derive(Debug, Serialize, TS)]
#[ts(rename = "ParamMergeProject")]
struct MergeProject {
    guid: String,
    name: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(rename = "ParamMergeCompatibility")]
enum Compatibility {
    Compatible,
    OtherGame,
    OtherVersion,
}

#[derive(Debug, Serialize, TS)]
#[ts(rename = "ParamMergePatch")]
struct PatchSource {
    name: String,
    version: String,
    compatibility: Compatibility,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ParamMergeSources")]
struct Sources {
    patches: Vec<PatchSource>,
    projects: Vec<MergeProject>,
    files_supported: bool,
    sources: Vec<Source>,
    output: String,
}

fn sources(cx: &TaskContext) -> Result<Sources> {
    let desc = cx.read(descriptor)?;
    let version = cx.read(|p| Ok(p.parts.get::<ParamBanks>()?.primary.version()))?;
    let show_other_games =
        cx.shared().get::<sb_settings::Settings>().param_editor.ParamEditor_DeltaPatcher_Import_Display_All_Entries;
    let words = cx.shared().get::<sb_settings::Localization>();
    let files = folder(cx)?.list(&[], &words, |n, m| cx.progress(n, m))?;
    let patches = files
        .into_iter()
        .filter_map(|f| {
            let header = f.header.ok()?;
            let compatibility = if header.project_type != desc.project_type.number() {
                if !show_other_games {
                    return None;
                }
                Compatibility::OtherGame
            } else if header.param_version != version {
                Compatibility::OtherVersion
            } else {
                Compatibility::Compatible
            };
            let version = version_text(header.param_version).unwrap_or_else(|| header.param_version.to_string());
            Some(PatchSource { name: f.name, version, compatibility })
        })
        .collect();
    let all = cx.shared().get::<Projects>();
    let projects: Vec<_> = all
        .list
        .iter()
        .filter(|p| p.project_type == desc.project_type && p.project_guid != desc.project_guid)
        .map(|p| MergeProject { guid: p.project_guid.clone(), name: p.project_name.clone() })
        .collect();
    let sources = desc
        .direct_merge_sources
        .iter()
        .filter_map(|s| match s.strip_prefix("project:") {
            Some(name) => projects.iter().find(|p| p.name == name).map(|p| Source::Project { guid: p.guid.clone() }),
            None => Some(Source::File { path: s.clone() }),
        })
        .collect();
    Ok(Sources {
        patches,
        projects,
        files_supported: regulation::supports_files(desc.project_type),
        sources,
        output: desc.direct_merge_output_path.clone(),
    })
}

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "DirectMergeConfig")]
struct Config {
    sources: Vec<Source>,
    output: String,
}

fn configure(project: &mut Project, args: Config) -> Result<()> {
    let projects = project.shared.get::<Projects>();
    let mut saved = Vec::new();
    for s in args.sources {
        let text = match s {
            Source::File { path } if !path.trim().is_empty() => path,
            Source::Project { guid } if !guid.is_empty() => {
                format!("project:{}", projects.descriptor(&guid)?.project_name)
            }
            _ => continue,
        };
        saved.push(text);
    }
    edit_descriptor(project, |d| {
        d.direct_merge_sources = saved;
        d.direct_merge_output_path = args.output;
    })
}

#[derive(Debug, Deserialize, TS)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
#[ts(rename = "AnalyseParams")]
enum Analyse {
    Deltas { patches: Vec<String>, strategy: Strategy },
    Direct { sources: Vec<Source>, include_project: bool, auto_upgrade: bool, strategy: Strategy },
}

#[derive(Debug)]
struct Active {
    id: u32,
    result: Option<Finished>,
    review: Option<Pending>,
}

impl Part for Active {}

#[derive(Debug, Clone)]
struct Finished {
    data: Arc<Analysis>,
    include_project: bool,
    version: u32,
    docs: Vec<DocId>,
}

fn stale() -> AppError {
    AppError::conflict("The analysis has been replaced")
}

fn current(project: &Project, id: u32) -> Result<&Finished> {
    let active = project.parts.get::<Active>()?;
    active.result.as_ref().filter(|_| active.id == id).ok_or_else(stale)
}

fn current_mut(project: &mut Project, id: u32) -> Result<&mut Finished> {
    let active = project.parts.get_mut::<Active>()?;
    if active.id != id {
        return Err(stale());
    }
    active.review = None;
    active.result.as_mut().ok_or_else(stale)
}

impl Finished {
    fn check_export(
        &self,
        project: &Project,
        id: u32,
        regulation: bool,
        words: &Localization,
        target: &Target,
    ) -> Result<()> {
        self.check_current(project, id)?;
        regulation::check_output(regulation.then_some(project), self.include_project, words, &self.data.inputs, target)
    }

    fn check_current(&self, project: &Project, id: u32) -> Result<()> {
        if !Arc::ptr_eq(&current(project, id)?.data, &self.data) {
            return Err(stale());
        }
        self.check(project)
    }

    fn check(&self, project: &Project) -> Result<()> {
        for &doc in &self.docs {
            project.check_version(doc, self.version)?
        }
        Ok(())
    }
}

fn analyse(cx: &TaskContext, args: Analyse) -> Result<u32> {
    let (id, version, docs) = cx.edit(|project| {
        project.take_back()?;
        let id = project.new_id();
        let docs = project.parts.get::<ParamBanks>()?.primary.docs().map(|doc| doc.id).collect();
        project.parts.insert(Active { id, result: None, review: None });
        Ok((id, project.version(), docs))
    })?;
    let include_project = matches!(&args, Analyse::Direct { include_project: true, .. });
    let analysis = match args {
        Analyse::Direct { sources, include_project, auto_upgrade, strategy } => {
            regulation::analyse(cx, &sources, include_project, auto_upgrade, strategy)?
        }
        Analyse::Deltas { patches, strategy } => {
            let base = cx.read(Base::of)?;
            let folder = folder(cx)?;
            let mut seen = HashSet::new();
            let mut entries = Vec::new();
            let mut sources = Vec::new();
            let mut inputs = Vec::new();
            for (i, name) in patches.iter().enumerate() {
                cx.progress(i, patches.len())?;
                if !seen.insert(name) {
                    continue;
                }
                if !is_safe_file_name(name) {
                    return Err(AppError::invalid("Invalid delta name"));
                }
                let patch = folder.read(name, &base.words)?;
                regulation::remember_input(&mut inputs, &folder.new_file(name, &base.words)?)?;
                sources.push(SourceInfo {
                    name: name.clone(),
                    original_version: patch.param_version.to_string(),
                    params: patch.params.len(),
                    changed: patch.params.len(),
                    upgraded: false,
                });
                entries.push((name.clone(), patch));
            }
            Analysis { plan: base.analyse(entries, strategy)?, sources, warnings: vec![], inputs }
        }
    };
    cx.edit(|project| {
        let result = Finished { data: Arc::new(analysis), include_project, version, docs };
        result.check(project)?;
        let active = project.parts.get_mut::<Active>()?;
        if id != active.id {
            return Err(stale());
        }
        active.result = Some(result);
        Ok(id)
    })
}

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "ParamMergeQuery")]
struct Query {
    id: u32,
    search: String,
    unresolved: bool,
    first: usize,
    count: usize,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ParamMergeRow")]
struct Row {
    index: usize,
    conflict: Conflict,
    field_name: String,
    resolved: bool,
    superseded: bool,
}

#[derive(Debug, Serialize, TS)]
#[ts(rename = "ParamMergeState")]
struct State {
    summary: Summary,
    strategy: Strategy,
    conflicts: usize,
    unresolved: usize,
    filtered: usize,
    stale: bool,
    sources: Vec<SourceInfo>,
    warnings: Vec<String>,
    rows: Vec<Row>,
}

fn state(project: &Project, args: Query) -> Result<State> {
    let result = current(project, args.id)?;
    let analysis = &result.data;
    let plan = &analysis.plan;
    let mut state = State {
        summary: plan.summary.clone(),
        strategy: plan.strategy,
        conflicts: plan.conflicts.len(),
        unresolved: 0,
        filtered: 0,
        sources: analysis.sources.clone(),
        warnings: analysis.warnings.clone(),
        rows: vec![],
        stale: result.check(project).is_err(),
    };
    let search = args.search.trim().to_lowercase();
    let matches = |s: &str| s.to_lowercase().contains(&search);
    for (index, c) in plan.conflicts.iter().enumerate() {
        let superseded = plan.superseded(c);
        let resolved = superseded || c.valid();
        if !resolved {
            state.unresolved += 1
        }
        if resolved && args.unresolved {
            continue;
        }
        if !search.is_empty()
            && !matches(&c.param)
            && !matches(&c.row_name)
            && !matches(&c.field)
            && !matches(&c.id.to_string())
            && !c
                .candidates
                .iter()
                .any(|candidate| matches(&candidate.value) || candidate.sources.iter().any(|s| matches(s)))
        {
            continue;
        }
        if state.filtered >= args.first && state.rows.len() < args.count.min(100) {
            state.rows.push(Row {
                index,
                conflict: c.clone(),
                field_name: c.field_name(project),
                resolved,
                superseded,
            });
        }
        state.filtered += 1;
    }
    Ok(state)
}

fn choose(project: &mut Project, args: Resolve) -> Result<()> {
    let result = current_mut(project, args.id)?;
    Arc::make_mut(&mut result.data).plan.choose(args.index, args.resolution)
}

fn snapshot(cx: &TaskContext, id: u32) -> Result<Finished> {
    cx.read(|project| {
        let result = current(project, id)?;
        result.check(project)?;
        Ok(result.clone())
    })
}

#[derive(Debug)]
struct Pending {
    id: u32,
    regulation: bool,
    target: Target,
}

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "ReviewParamExport")]
struct ReviewExport {
    id: u32,
    name: String,
    regulation: bool,
}

#[derive(Debug, Serialize, TS)]
#[ts(rename = "ParamExportReview")]
struct Review {
    id: u32,
    question: Option<String>,
}

fn export_path(cx: &TaskContext, name: &str, regulation: bool, words: &Localization) -> Result<PathBuf> {
    if regulation {
        Ok(regulation::path(name))
    } else {
        folder(cx)?.new_file(name, words)
    }
}

fn review_export(cx: &TaskContext, args: ReviewExport) -> Result<Review> {
    let result = snapshot(cx, args.id)?;
    result.data.plan.check_resolved()?;
    let words = cx.shared().get::<Localization>();
    let path = export_path(cx, &args.name, args.regulation, &words)?;
    let target = Target::at(&path, &words)?;
    let question =
        target.exists().then(|| words.format("PARAM_Merge_Overwrite", &[&target.selected.display().to_string()]));
    cx.edit(|project| {
        result.check_export(project, args.id, args.regulation, &words, &target)?;
        let id = project.new_id();
        project.parts.get_mut::<Active>()?.review = Some(Pending { id, regulation: args.regulation, target });
        Ok(Review { id, question })
    })
}

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "ExportParamMerge")]
struct Export {
    id: u32,
    /// A regulation file path or a patch name in the user's delta folder.
    name: String,
    regulation: bool,
    overwrite: bool,
    review: Option<u32>,
}

fn export(cx: &TaskContext, args: Export) -> Result<()> {
    let result = snapshot(cx, args.id)?;
    let words = cx.shared().get::<Localization>();
    let path = export_path(cx, &args.name, args.regulation, &words)?;
    let target = if let Some(id) = args.review {
        let pending = cx.edit(|project| {
            result.check_current(project, args.id)?;
            let review = &mut project.parts.get_mut::<Active>()?.review;
            review.take_if(|pending| pending.id == id).ok_or_else(|| output::changed(&words))
        })?;
        if pending.regulation != args.regulation
            || pending.target.selected != std::path::absolute(&path).in_file(&path)?
            || pending.target.exists() != args.overwrite
        {
            return Err(output::changed(&words));
        }
        pending.target
    } else {
        // Legacy callers can create files. A boolean alone cannot authorize replacement.
        let target = Target::at(&path, &words)?;
        if target.exists() {
            return Err(output::changed(&words));
        }
        target
    };
    let guard =
        |project: &Project, target: &Target| result.check_export(project, args.id, args.regulation, &words, target);
    cx.read(|project| guard(project, &target))?;
    let patch = result.data.plan.resolved()?;
    let bytes = if args.regulation { regulation::build(cx, &patch)? } else { patch.write()? };
    let target = target.prepare(&words)?;
    let stage = sb_settings::stage_file(&target.resolved, &bytes)?;
    cx.read(|project| {
        stage.commit_if(target.exists(), || {
            guard(project, &target)?;
            target.check(&words)
        })
    })
}

fn import(cx: &TaskContext, id: u32) -> Result<ImportCounts> {
    let result = snapshot(cx, id)?;
    let words = cx.shared().get::<sb_settings::Localization>();
    let patch = result.data.plan.resolved()?;
    let mut changes = Vec::new();
    let mut counts = ImportCounts::default();
    for (index, delta) in patch.params.iter().enumerate() {
        cx.progress(index, patch.params.len())?;
        cx.message(&delta.name);
        let (doc, vanilla, is_table) = cx.read(|project| {
            let banks = project.parts.get::<ParamBanks>()?;
            let doc = banks
                .primary
                .get(&delta.name)
                .ok_or_else(|| AppError::not_found(format!("Missing param {}", delta.name)))?;
            Ok((
                doc.clone(),
                banks.vanilla.get(&delta.name).cloned(),
                is_table_param(project.parts.get::<ParamAssets>()?, &delta.name),
            ))
        })?;
        let modified = HashSet::new();
        let target =
            ImportTarget { doc: &doc, vanilla: vanilla.as_ref().map(|d| d.param()), is_table, modified: &modified };
        let change = import_merged(&target, delta, &words)?;
        if !change.is_empty() {
            counts.params += 1;
            counts.changed += change.changed.len();
            counts.deleted += change.removed.len();
            counts.added += change.added.len();
            changes.push(change);
        }
    }
    cx.edit(|project| {
        result.check_current(project, id)?;
        let title =
            Description::new(words.format("PARAM_DeltaPatcher_Import_Action_Name", &[&patch.tag.unwrap_or_default()]));
        if let Some(action) = ImportPatch::new(project, changes, title)? {
            project.execute(HISTORY, Box::new(action))?;
        }
        project.parts.remove::<Active>();
        Ok(counts)
    })
}
