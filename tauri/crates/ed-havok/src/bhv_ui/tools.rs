//! Search, Used By and Problems (`BhvSearchTool.cs`, `BhvUsedByTool.cs`, `BhvProblemsTool.cs`). Each keeps what it found last.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use indexmap::IndexMap;
use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{AppError, DocId, ListRow, ListSource, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_scripts::bhv::{v12, Bhv};
use sb_settings::localization::Argument;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::edits::parse_bytes;
use super::meaning::{CHANGE_STATE_MATRIX_PARAM, SP_EFFECT_PARAM};
use super::records::{read_i32, tae_animation};
use super::{number, selection, shown, words, BhvViews};
use crate::behavior_core::Animations;
use crate::bhv_backend::labels::location_label;
use crate::bhv_backend::{
    check, find_bytes, records, BhvBank, BhvCheckContext, BhvFieldType, BhvPlace, BhvRecordKind, BhvRefKind,
    BhvSelection, BhvSeverity,
};

/// More are counted, but not listed.
const MAX_RESULTS: usize = 5000;

pub(super) fn register(r: &mut Registry) {
    r.list("bhv/results", Arc::new(Results));
    // The known fields of the file that is shown, which depend on its version and kind
    r.query("bhv/search/fields", |project, (): ()| {
        let Some(file) = shown(project)? else { return Ok(Vec::new()) };
        let words = words(project);
        let mut known = IndexMap::new();
        for field in records(file.bhv()).flat_map(|record| record.fields) {
            known.entry(field.label_key).or_insert(field.r#type);
        }
        let choice = |(key, r#type): (&str, BhvFieldType)| BhvSearchField {
            key: key.to_owned(),
            label: words.get(key).to_owned(),
            is_float: r#type == BhvFieldType::F32,
        };
        Ok(known.into_iter().map(choice).collect())
    });
    // What the last run of a tool had to say. Null before the first
    r.query("bhv/report", |project, tool: BhvTool| {
        let found = project.parts.get::<BhvViews>()?.tools.0.get(&tool);
        Ok(found.map(|(report, _)| report.clone()))
    });
    r.query("bhv/used-by/selected", |project, (): ()| selected_reference(project));
    r.task("bhv/search", |cx: TaskContext, args: BhvSearch| run_search(&cx, args));
    r.task("bhv/used-by", |cx: TaskContext, args: BhvUsedBy| run_used_by(&cx, args));
    r.task("bhv/check", |cx: TaskContext, args: BhvCheck| run_check(&cx, args));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, TS)]
enum BhvTool {
    Search,
    UsedBy,
    Problems,
}

/// Which files a tool goes through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
enum BhvScope {
    /// The one that is shown.
    File,
    /// All of its binder.
    Binder,
    /// Those with unsaved changes.
    Modified,
    All,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct BhvSearchField {
    key: String,
    label: String,
    is_float: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
enum BhvSearchFor {
    /// The value of a known field.
    Field,
    ConditionType,
    StateId,
    StateKind,
    /// Bytes anywhere in raw data.
    Bytes,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
struct BhvSearch {
    scope: BhvScope,
    search_for: BhvSearchFor,
    /// The key of the field, for `Field`.
    field: Option<String>,
    /// A number, or hex digits.
    text: String,
}

/// Something outside of the files that fields name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
struct BhvReference {
    kind: BhvRefKind,
    id: i32,
}

#[derive(Debug, Clone, Deserialize, TS)]
struct BhvUsedBy {
    scope: BhvScope,
    reference: BhvReference,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
struct BhvCheck {
    scope: BhvScope,
    /// Reads the time acts of each character, which takes long for the player.
    with_tae: bool,
}

/// What a tool has to say about a run. The results are in the list `bhv/results`.
#[derive(Debug, Clone, Default, Serialize, TS)]
struct BhvReport {
    run: u32,
    summary: Vec<String>,
}

/// What each tool found last.
#[derive(Debug, Default)]
pub(super) struct Found(HashMap<BhvTool, (BhvReport, Vec<Hit>)>);

#[derive(Debug)]
struct Hit {
    doc: DocId,
    place: BhvPlace,
    /// Its binder and name.
    file: Arc<str>,
    /// The offset, or for a problem its severity.
    tag: String,
    severity: Option<BhvSeverity>,
    text: String,
}

struct Searched {
    doc: DocId,
    binder: String,
    label: Arc<str>,
    bhv: Arc<Bhv>,
}

fn searched(project: &Project, scope: BhvScope) -> Result<Vec<Searched>> {
    let bank = project.parts.get::<BhvBank>()?;
    let shown = shown(project)?;
    let words = words(project);
    let needs_file = || AppError::refused(words.get("BHV_Tool_Scope_Needs_File"));
    let binder = shown.map(|file| bank.binder_of(file.id)).transpose()?;
    let documents = project.documents();
    let mut files = Vec::new();
    let binders = match (scope, binder) {
        (BhvScope::File | BhvScope::Binder, None) => return Err(needs_file()),
        (BhvScope::File | BhvScope::Binder, Some(binder)) => std::slice::from_ref(binder),
        _ => bank.binders(),
    };
    for binder in binders {
        let is_searched = |doc: DocId| match scope {
            BhvScope::File => shown.is_some_and(|file| file.id == doc),
            BhvScope::Modified => documents.is_unsaved(doc),
            BhvScope::Binder | BhvScope::All => true,
        };
        files.extend(binder.files().iter().filter(|file| is_searched(file.id)).map(|file| Searched {
            doc: file.id,
            binder: binder.name.clone(),
            label: format!("{}/{}", binder.name, file.name()).into(),
            bhv: file.bhv().clone(),
        }));
    }
    Ok(files)
}

/// Keeps the first results and counts them all.
#[derive(Default)]
struct Collected {
    hits: Vec<Hit>,
    total: usize,
}

impl Collected {
    fn add(&mut self, file: &Searched, place: BhvPlace, tag: String, text: impl FnOnce() -> String) {
        self.total += 1;
        if self.hits.len() < MAX_RESULTS {
            let hit = Hit { doc: file.doc, place, file: file.label.clone(), tag, severity: None, text: text() };
            self.hits.push(hit);
        }
    }

    fn finish(self, cx: &TaskContext, tool: BhvTool, summary: String) -> Result<BhvReport> {
        let mut summary = vec![summary];
        if self.total > self.hits.len() {
            let words = cx.shared().get::<Localization>();
            summary.push(words.format("BHV_Tool_Results_Capped", &[&self.hits.len()]));
        }
        keep(cx, tool, self.hits, summary)
    }
}

fn keep(cx: &TaskContext, tool: BhvTool, hits: Vec<Hit>, summary: Vec<String>) -> Result<BhvReport> {
    cx.uncancellable().edit(|project| {
        let run = project.new_id();
        let report = BhvReport { run, summary };
        project.parts.get_mut::<BhvViews>()?.tools.0.insert(tool, (report.clone(), hits));
        Ok(report)
    })
}

fn run_search(cx: &TaskContext, args: BhvSearch) -> Result<BhvReport> {
    let words = &*cx.shared().get::<Localization>();
    cx.title(words.get("BHV_SearchTool_Header"));
    let wrong = || AppError::invalid(words.format("PROPS_Invalid_Value", &[&args.text]));
    // Which of the two it is depends on the field
    let number = sb_params::parse_integer(&args.text).ok();
    let float = sb_params::parse_f32(&args.text).ok();
    let pattern = parse_bytes(&args.text);
    let files = cx.read(|project| searched(project, args.scope))?;
    let is_float = |key: &str| {
        let mut known = files.iter().flat_map(|file| records(&file.bhv)).flat_map(|record| record.fields);
        known.find(|field| field.label_key == key).is_some_and(|field| field.r#type == BhvFieldType::F32)
    };
    let is_valid = match args.search_for {
        BhvSearchFor::Bytes => pattern.is_some(),
        BhvSearchFor::Field if args.field.as_deref().is_some_and(is_float) => float.is_some(),
        _ => number.is_some(),
    };
    if !is_valid {
        return Err(wrong());
    }
    let pattern = pattern.unwrap_or_default();

    let mut found = Collected::default();
    for (done, file) in files.iter().enumerate() {
        cx.progress(done, files.len())?;
        let bhv = &*file.bhv;
        for record in records(bhv) {
            let place = record.place;
            let label = || location_label(bhv, record.kind, place, words);
            let has_number = |value: Option<i32>| value.is_some() && value == number;
            match args.search_for {
                BhvSearchFor::ConditionType if record.kind == BhvRecordKind::ConditionData => {
                    if has_number(place.condition(bhv).map(|condition| condition.r#type.into())) {
                        found.add(file, place, String::new(), label);
                    }
                }
                BhvSearchFor::StateId | BhvSearchFor::StateKind if record.kind == BhvRecordKind::StateBody => {
                    let is_id = args.search_for == BhvSearchFor::StateId;
                    if has_number(place.state(bhv).map(|state| if is_id { state.id } else { state.kind }.into())) {
                        found.add(file, place, String::new(), label);
                    }
                }
                BhvSearchFor::Field => {
                    let wanted = record.fields.iter().filter(|field| Some(field.label_key) == args.field.as_deref());
                    for field in wanted {
                        let Some(value) = field.read(record.data) else { continue };
                        let is_match = match field.r#type {
                            // By its bits, so that 0 isn't -0
                            BhvFieldType::F32 => float.is_some_and(|float| float.to_bits() == (value as f32).to_bits()),
                            _ => has_number(Some(value as i32)),
                        };
                        if is_match {
                            found.add(file, place, format!("0x{:02X}", field.offset), label);
                        }
                    }
                }
                BhvSearchFor::Bytes => {
                    for offset in find_bytes(record.data, &pattern) {
                        let kind = format!("BHV_Record_{:?}", record.kind);
                        let text = || format!("{}  ·  {}", label(), words.get(&kind));
                        found.add(file, place, format!("0x{offset:02X}"), text);
                    }
                }
                _ => {}
            }
        }
    }
    let summary = words.format("BHV_SearchTool_Summary", &[&found.total, &files.len()]);
    found.finish(cx, BhvTool::Search, summary)
}

/// What the selected animation record, transition or condition names.
fn selected_reference(project: &Project) -> Result<Option<BhvReference>> {
    let Some(file) = shown(project)? else { return Ok(None) };
    let bhv = &**file.bhv();
    let Some(place) = selection(project).target() else { return Ok(None) };
    let found = match place {
        BhvPlace::Animation { animation } => {
            tae_animation(bhv, number(animation)).map(|id| (BhvRefKind::TaeAnimation, id))
        }
        BhvPlace::Transition { .. } if bhv.version >= 10 => place
            .transition(bhv)
            .and_then(|transition| read_i32(&transition.params, v12::PARAMS_CHANGE_STATE_MATRIX_ID))
            .filter(|row| *row != 0)
            .map(|row| (BhvRefKind::ChangeStateMatrixParam, row)),
        BhvPlace::Condition { .. } if bhv.version != 10 => place
            .condition(bhv)
            .filter(|condition| condition.r#type == 43)
            .and_then(|condition| read_i32(&condition.data, v12::CONDITION43_SP_EFFECT_ID))
            .map(|row| (BhvRefKind::SpEffectParam, row)),
        _ => None,
    };
    Ok(found.map(|(kind, id)| BhvReference { kind, id }))
}

fn run_used_by(cx: &TaskContext, args: BhvUsedBy) -> Result<BhvReport> {
    let words = &*cx.shared().get::<Localization>();
    cx.title(words.get("BHV_UsedByTool_Header"));
    let files = cx.read(|project| searched(project, args.scope))?;
    let BhvReference { kind, id } = args.reference;
    let (mut found, mut in_files) = (Collected::default(), 0);
    for (done, file) in files.iter().enumerate() {
        cx.progress(done, files.len())?;
        let before = found.total;
        for record in records(&file.bhv) {
            for field in record.fields.iter().filter(|field| field.refers == Some(kind)) {
                if field.read(record.data) == Some(id.into()) {
                    let at = || location_label(&file.bhv, record.kind, record.place, words);
                    let text = || format!("{}  ·  {}", at(), words.get(field.label_key));
                    found.add(file, record.place, format!("0x{:02X}", field.offset), text);
                }
            }
        }
        in_files += usize::from(found.total > before);
    }
    let kind = format!("BHV_UsedByTool_Kind_{kind:?}");
    let arguments: [&dyn Argument; 5] = [&words.get(&kind), &id, &found.total, &in_files, &files.len()];
    let summary = words.format("BHV_UsedByTool_Summary", &arguments);
    found.finish(cx, BhvTool::UsedBy, summary)
}

fn run_check(cx: &TaskContext, args: BhvCheck) -> Result<BhvReport> {
    let words = &*cx.shared().get::<Localization>();
    cx.title(words.get("BHV_ProblemsTool_Header"));
    let (files, matrix_rows, sp_effect_rows) = cx.read(|project| {
        let rows_of = |param: &str| -> Option<HashSet<i32>> {
            let param = project.parts.get::<ed_param::bank::ParamBanks>().ok()?.primary.get(param)?;
            Some(param.param().rows().iter().map(|row| row.id).collect())
        };
        Ok((searched(project, args.scope)?, rows_of(CHANGE_STATE_MATRIX_PARAM), rows_of(SP_EFFECT_PARAM)))
    })?;
    let mut notes = Vec::new();
    if matrix_rows.is_none() || sp_effect_rows.is_none() {
        notes.push(words.get("BHV_ProblemsTool_Skipped_Params").to_owned());
    }

    let mut animations: HashMap<&str, Option<HashSet<i64>>> = HashMap::new();
    if args.with_tae {
        let mut characters: Vec<_> = files.iter().map(|file| file.binder.as_str()).collect();
        characters.dedup();
        let count = characters.len();
        for (done, character) in characters.into_iter().enumerate() {
            let cx = cx.part(done as f32 / count as f32 * 0.9, (done + 1) as f32 / count as f32 * 0.9);
            cx.check()?;
            // They may have been saved since they were read
            cx.edit(|project| {
                Animations::forget(project, character);
                Ok(())
            })?;
            let read = match Animations::load(&cx, character) {
                Ok(read) => Some(read.time_act_ids().collect::<HashSet<_>>()).filter(|ids| !ids.is_empty()),
                Err(error) if error.code == sb_contract::ErrorCode::Cancelled => return Err(error),
                Err(error) => {
                    tracing::warn!("{character}: {error}");
                    None
                }
            };
            animations.insert(character, read);
        }
        let mut missing: Vec<_> = files.iter().map(|file| file.binder.as_str()).collect();
        missing.dedup();
        missing.retain(|name| matches!(animations.get(name), Some(None)));
        if !missing.is_empty() {
            let names = missing.iter().take(8).copied().collect::<Vec<_>>().join(", ");
            notes.push(words.format("BHV_ProblemsTool_Skipped_Time_Acts", &[&missing.len(), &names]));
        }
    }

    let mut counts = [0; 3];
    let mut found = [Vec::new(), Vec::new(), Vec::new()];
    for file in &files {
        cx.check()?;
        let context = BhvCheckContext {
            tae_animations: animations.get(file.binder.as_str()).and_then(Option::as_ref),
            change_state_matrix_rows: matrix_rows.as_ref(),
            sp_effect_rows: sp_effect_rows.as_ref(),
        };
        for finding in check(&file.bhv, &context) {
            let severity = finding.severity as usize;
            counts[severity] += 1;
            if found[severity].len() == MAX_RESULTS {
                continue;
            }
            let tag = ["BHV_ProblemsTool_Error", "BHV_ProblemsTool_Warning", "BHV_ProblemsTool_Note"][severity];
            let arguments: Vec<_> = finding.args.iter().map(|argument| argument as &dyn Argument).collect();
            let at = location_label(&file.bhv, finding.record, finding.place, words);
            found[severity].push(Hit {
                doc: file.doc,
                place: finding.place,
                file: file.label.clone(),
                tag: words.get(tag).to_owned(),
                severity: Some(finding.severity),
                text: format!("{at}:  {}", words.format(finding.problem.text_key(), &arguments)),
            });
        }
    }
    let [errors, warnings, others] = counts;
    let summary = words.format("BHV_ProblemsTool_Summary", &[&files.len(), &errors, &warnings, &others]);
    notes.insert(0, summary);
    let mut hits: Vec<_> = found.into_iter().flatten().collect();
    hits.truncate(MAX_RESULTS);
    keep(cx, BhvTool::Problems, hits, notes)
}

/// `{ tool, run, notes }`. Cells: the file, the tag, the text, and `Error`, `Warning`, `Note` or nothing. A click shows the
/// record.
struct Results;

#[derive(Debug, Clone, Copy, Deserialize)]
struct ResultArgs {
    tool: BhvTool,
    run: u32,
    /// Also lists the notes among the problems.
    #[serde(default)]
    notes: bool,
}

fn results<'a>(project: &'a Project, args: &Json) -> Result<(ResultArgs, &'a [Hit])> {
    let args = ResultArgs::deserialize(args).map_err(|error| AppError::invalid(error.to_string()))?;
    let found = project.parts.get::<BhvViews>()?.tools.0.get(&args.tool);
    let found = found.filter(|(report, _)| report.run == args.run).map(|(_, hits)| hits.as_slice());
    Ok((args, found.unwrap_or_default()))
}

impl ListSource for Results {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let (args, hits) = results(project, args)?;
        let is_shown = |hit: &Hit| args.notes || hit.severity != Some(BhvSeverity::Note);
        let rows = (0..).zip(hits).filter(|(_, hit)| is_shown(hit)).map(|(row, _)| row).collect();
        Ok(ListContent { rows, docs: Vec::new() })
    }

    fn rows(&self, project: &Project, args: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let (_, hits) = results(project, args)?;
        let row = |id: &u32| match hits.get(*id as usize) {
            Some(hit) => {
                let severity = hit.severity.map(|severity| format!("{severity:?}")).unwrap_or_default();
                ListRow::new(*id, vec![hit.file.to_string(), hit.tag.clone(), hit.text.clone(), severity])
            }
            None => ListRow::gone(*id),
        };
        Ok(rows.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let Some(row) = selection.active.or(selection.ids.first().copied()) else { return Ok(()) };
        let found = results(project, args)?.1.get(row as usize).map(|hit| (hit.doc, hit.place));
        let Some((doc, place)) = found else { return Ok(()) };
        project.take_back()?;
        BhvSelection::jump(project, doc, place)
    }
}
