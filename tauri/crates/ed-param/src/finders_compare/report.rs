//! What differs between the project's params and those of the game or another project, as text (`GenerateReport`).

use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::sync::Arc;

use sb_contract::list::ListContent;
use sb_contract::services::Platform;
use sb_contract::{AppError, ListRow, ListSource, Part, Project, ProjectType, Registry, Result, TaskContext};
use sb_core::app_host;
use sb_params::{Column, DefType};
use sb_settings::localization::Argument;
use sb_settings::settings::json::NEWLINE;
use sb_settings::{Assets, Localization, Settings};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::compare::{self, loaded_as};
use super::finds::Targets;
use super::parsed;
use crate::assets::{ParamAssets, RowNames};
use crate::bank::{ParamBanks, ParamDoc};

pub fn register(r: &mut Registry) {
    r.task("param/report/make", |cx, args: MakeReport| make(&cx, args));
    r.query("param/report/state", |project, (): ()| {
        Ok(project.parts.get::<Report>().ok().map(|report| report.state.clone()))
    });
    r.task("param/report/copy", |cx, (): ()| copy(&cx));
    r.edit("param/report/clear", |project, (): ()| {
        project.parts.remove::<Report>();
        Ok(())
    });
    r.list("param/report", Arc::new(ReportLines));
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
pub struct MakeReport {
    /// The guid of the other project, whose params are loaded first when they aren't. Null for the game.
    pub against: Option<String>,
    /// Name the rows as an import of names would, but only in the report. The names of the other side are for rows that have
    /// none here.
    pub import_own_names: bool,
    pub import_other_names: bool,
    /// The names of the params to look at. Empty for all.
    pub targets: Vec<String>,
}

/// The last report. Its lines are the list `param/report`.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct ReportState {
    pub run: u32,
    /// What it is about, as in its first line.
    pub against: String,
    pub targets: Vec<String>,
    /// Those of `targets` that there is no param for.
    pub unknown: Vec<String>,
    /// How many params were compared, and how many of them differ or are missing.
    pub params: usize,
    pub different: usize,
    pub lines: usize,
    /// What the user has to know, such as that names couldn't be read or that some fields weren't compared.
    pub warnings: Vec<String>,
}

struct Report {
    state: ReportState,
    text: Lines,
}

impl Part for Report {}

/// A long text, with quick access to its lines.
#[derive(Default)]
struct Lines {
    text: Arc<str>,
    /// Where each begins.
    starts: Vec<usize>,
}

impl Lines {
    fn new(text: String) -> Self {
        let after = text.match_indices('\n').map(|(at, _)| at + 1).filter(|start| *start < text.len());
        let starts = std::iter::once(0).chain(after).collect();
        Self { text: text.into(), starts }
    }

    fn get(&self, line: usize) -> Option<&str> {
        let from = *self.starts.get(line)?;
        let to = self.starts.get(line + 1).copied().unwrap_or(self.text.len());
        Some(self.text[from..to].trim_end_matches(['\r', '\n']))
    }
}

/// Everything the report is made of, copied so that the project isn't locked meanwhile.
struct Sides {
    own_name: String,
    other_name: String,
    /// The params of the project, each with that of the other side.
    params: Vec<(ParamDoc, Option<ParamDoc>)>,
    targets: Targets,
    game: ProjectType,
    language: String,
}

impl Sides {
    fn of(project: &Project, words: &Localization, args: &MakeReport) -> Result<Self> {
        let banks = project.parts.get::<ParamBanks>()?;
        let bank = match &args.against {
            None => &banks.vanilla,
            // It was unloaded this very moment
            Some(guid) => loaded_as(project, guid)
                .ok_or_else(|| AppError::conflict(words.get("PARAM_ComparisonReport_Comparison_Bank_No_Load")))?,
        };
        let other_name = match args.against {
            None => words.get("PARAM_ComparisonReport_Vanilla_Select").to_owned(),
            Some(_) => bank.name().to_owned(),
        };
        let targets = Targets::new(banks, &args.targets);
        // In the order of the files, as in C#
        let docs = banks.primary.docs().filter(|doc| targets.docs.contains(&doc.id));
        let descriptor = app_host::descriptor(project)?;
        let language = &project.shared.get::<Settings>().param_editor.ParamEditor_Import_Language;
        let languages = &project.parts.get::<ParamAssets>()?.row_name_languages;
        let folder = languages.iter().find(|known| known.name == *language).map(|known| &known.folder);
        Ok(Self {
            own_name: descriptor.project_name.clone(),
            other_name,
            params: docs.map(|doc| (doc.clone(), bank.get(&doc.name).cloned())).collect(),
            targets,
            game: descriptor.project_type,
            language: folder.unwrap_or(language).clone(),
        })
    }
}

fn make(cx: &TaskContext, args: MakeReport) -> Result<ReportState> {
    let words = cx.shared().get::<Localization>();
    let from = match &args.against {
        Some(guid) if cx.read(|project| Ok(loaded_as(project, guid).is_none()))? => {
            compare::load(&cx.part(0.0, 0.5), guid)?;
            0.5
        }
        _ => 0.0,
    };
    cx.title(words.get("PARAM_ComparisonReport_Generating_Report"));
    let cx = &cx.part(from, 1.0);
    let sides = cx.read(|project| Sides::of(project, &words, &args))?;
    let names = Names::read(cx, &sides, &args);
    let mut writer = Writer { words: &words, sides: &sides, names, text: String::new(), has_other_fields: false };
    let mut different = 0;
    writer.line(&words.format("PARAM_Comparison_Report_Hint", &[&sides.other_name, &sides.own_name]));
    for (done, (own, other)) in sides.params.iter().enumerate() {
        cx.message(words.format("PARAM_ComparisonReport_Current_Param", &[&own.name]));
        let before = writer.text.len();
        match other {
            Some(other) => writer.param(own, other),
            None => {
                writer.line(&words.format("PARAM_Comparison_Report_Missing_Param_Key", &[&own.name, &sides.other_name]))
            }
        }
        different += usize::from(writer.text.len() > before);
        cx.progress(done + 1, sides.params.len())?;
    }

    let mut warnings = writer.names.warnings;
    if writer.has_other_fields {
        let names: [&dyn Argument; 2] = [&sides.own_name, &sides.other_name];
        warnings.push(words.format("PARAM_ComparisonReport_Other_Fields", &names));
    }
    let text = Lines::new(writer.text);
    let params = sides.params.len();
    let Sides { other_name: against, targets: Targets { given: targets, unknown, .. }, .. } = sides;
    cx.edit(|project| {
        let run = project.new_id();
        let lines = text.starts.len();
        let state = ReportState { run, against, targets, unknown, params, different, lines, warnings };
        project.parts.insert(Report { state: state.clone(), text });
        Ok(state)
    })
}

/// Names of rows from the files that come with the program.
#[derive(Default)]
struct Names {
    own: Option<HashMap<String, RowNames>>,
    other: Option<HashMap<String, RowNames>>,
    empty_only: bool,
    warnings: Vec<String>,
}

impl Names {
    fn read(cx: &TaskContext, sides: &Sides, args: &MakeReport) -> Self {
        if !args.import_own_names && !args.import_other_names {
            return Self::default();
        }
        let (assets, text) = (Assets::path("PARAM"), app_host::text(cx.shared()));
        let (names, warnings) = ParamAssets::read_row_names(sides.game, &assets, &sides.language, None, &text);
        warnings.iter().for_each(app_host::log_warning);
        let names: HashMap<_, _> = names.into_iter().collect();
        let mut warnings: Vec<_> = warnings.into_iter().map(|warning| warning.message).collect();
        if names.is_empty() && warnings.is_empty() {
            let folder = assets.join(sides.game.folder()).join("Param Row Names").join(&sides.language);
            warnings.push(text("PARAM_RowNames_Failed_To_Find_Row_Name_Dir", &[&folder.display().to_string()]));
        }
        Self {
            own: args.import_own_names.then(|| names.clone()),
            other: args.import_other_names.then_some(names),
            empty_only: cx.shared().get::<Settings>().param_editor.Param_RowNameImport_ReplaceEmptyNamesOnly,
            warnings,
        }
    }

    /// The names of all rows of a param as an import would leave them.
    fn of(&self, doc: &ParamDoc, names: Option<&HashMap<String, RowNames>>) -> Vec<String> {
        let mut by_id = HashMap::new();
        for entry in names.and_then(|names| names.get(&doc.name)).iter().flat_map(|names| &names.entries) {
            by_id.entry(entry.id).or_insert_with(|| entry.entries.iter());
        }
        let name = |row: &sb_params::Row| {
            let own = row.name.as_deref().unwrap_or_default();
            // Counts the rows with this ID also when the name isn't used
            let imported = by_id.get_mut(&row.id).and_then(Iterator::next);
            imported.filter(|_| !self.empty_only || own.is_empty()).map_or(own, String::as_str).to_owned()
        };
        doc.param().rows().iter().map(name).collect()
    }
}

struct Writer<'a> {
    words: &'a Localization,
    sides: &'a Sides,
    names: Names,
    text: String,
    /// Whether some params have fields that weren't compared.
    has_other_fields: bool,
}

impl Writer<'_> {
    fn line(&mut self, line: &str) {
        self.text.push_str(line);
        self.text.push('\n');
    }

    fn param(&mut self, own: &ParamDoc, other: &ParamDoc) {
        let before = self.text.len();
        let heading = format!("\n[-- {} --]\n", own.name);
        self.text.push_str(&heading);
        let start = self.text.len();
        let sides = self.sides;
        self.missing_fields(own, other, &sides.other_name);
        self.missing_fields(other, own, &sides.own_name);
        if self.text.len() > start {
            self.has_other_fields = true;
            self.text.push('\n');
        }
        self.rows(own, other);
        if self.text.len() == start {
            self.text.truncate(before);
        }
    }

    /// Names the fields that a param doesn't have on the other side, which has another version of the params.
    fn missing_fields(&mut self, of: &ParamDoc, there: &ParamDoc, side: &str) {
        let known: HashSet<_> = there.param().columns().iter().map(Column::field_index).collect();
        let missing = fields(of).filter(|(_, column)| !known.contains(&column.field_index()));
        let missing: Vec<_> = missing.map(|(name, _)| name).collect();
        if !missing.is_empty() {
            let line = self.words.format("PARAM_ComparisonReport_Missing_Fields", &[&side, &missing.join(", ")]);
            self.line(&line);
        }
    }

    fn rows(&mut self, own: &ParamDoc, other: &ParamDoc) {
        let names = self.names.of(own, self.names.own.as_ref());
        let other_names = self.names.other.as_ref().map(|names| self.names.of(other, Some(names)));
        let fields = common_fields(own, other);
        for (index, row) in own.param().rows().iter().enumerate() {
            let same = other.rows_with_id(row.id).nth(own.occurrence(index));
            let other_name = same.and_then(|same| other_names.as_ref()?.get(same));
            let name = Some(&names[index]).filter(|name| !name.is_empty()).or(other_name);
            let name = name.map_or("", String::as_str);
            let Some(same) = same else {
                let line = match name {
                    "" => {
                        self.words.format("PARAM_Comparison_Report_Missing_Row_ID", &[&row.id, &self.sides.other_name])
                    }
                    _ => {
                        let args: [&dyn Argument; 3] = [&row.id, &name, &self.sides.other_name];
                        self.words.format("PARAM_Comparison_Report_Missing_Row_ID_With_Name", &args)
                    }
                };
                self.line(&line);
                continue;
            };
            if own.param().rows_equal(index, other.param(), same).unwrap_or(false) {
                continue;
            }
            let before = self.text.len();
            let _ = match name {
                "" => writeln!(self.text, "  {}:", row.id),
                _ => writeln!(self.text, "  {} {name}:", row.id),
            };
            let start = self.text.len();
            for (field, ours, theirs) in &fields {
                let (Ok(ours), Ok(theirs)) = (own.param().value(index, ours), other.param().value(same, theirs)) else {
                    continue;
                };
                if ours != theirs {
                    let _ = writeln!(self.text, "    [{field}]: {theirs} -> {ours}");
                }
            }
            match self.text.len() == start {
                true => self.text.truncate(before),
                false => self.text.push('\n'),
            }
        }
    }
}

/// The fields of a param with their names, without those that only fill space.
fn fields(doc: &ParamDoc) -> impl Iterator<Item = (&str, &Column)> {
    let def = doc.param().applied_paramdef();
    let columns = doc.param().columns().iter().filter(|column| column.display_type() != DefType::Dummy8);
    columns.filter_map(move |column| Some((column.field(def?)?.internal_name.as_str(), column)))
}

/// The fields that both versions of a param have.
fn common_fields<'a>(own: &'a ParamDoc, other: &'a ParamDoc) -> Vec<(&'a str, &'a Column, &'a Column)> {
    let theirs: HashMap<_, _> = other.param().columns().iter().map(|column| (column.field_index(), column)).collect();
    let both = |(name, ours): (&'a str, &'a Column)| Some((name, ours, *theirs.get(&ours.field_index())?));
    fields(own).filter_map(both).collect()
}

/// Puts the whole text on the clipboard. It can be too long to pass through the page.
fn copy(cx: &TaskContext) -> Result<()> {
    let text = cx.read(|project| Ok(project.parts.get::<Report>().ok().map(|report| report.text.text.clone())))?;
    let words = cx.shared().get::<Localization>();
    let text = text.ok_or_else(|| AppError::not_found(words.get("PARAM_ComparisonReport_Error_No_Report")))?;
    let platform = cx.shared().service::<dyn Platform>();
    let platform = platform.ok_or_else(|| AppError::unsupported("There is no clipboard"))?;
    platform.write_clipboard(&text.replace('\n', NEWLINE))
}

/// The arguments of the list `param/report`. Its rows are the lines, with one cell each, and none when there was another
/// report since.
#[derive(Debug, Clone, Copy, Deserialize)]
struct ListArgs {
    run: u32,
}

struct ReportLines;

fn lines<'a>(project: &'a Project, args: &Json) -> Result<Option<&'a Lines>> {
    let ListArgs { run } = parsed(args)?;
    Ok(project.parts.get::<Report>().ok().filter(|report| report.state.run == run).map(|report| &report.text))
}

impl ListSource for ReportLines {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let count = lines(project, args)?.map_or(0, |lines| lines.starts.len());
        Ok(ListContent { rows: (0..count as u32).collect(), docs: Vec::new() })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let lines = lines(project, args)?;
        let row = |id: &u32| match lines.and_then(|lines| lines.get(*id as usize)) {
            Some(line) => ListRow::new(*id, vec![line.to_owned()]),
            None => ListRow::gone(*id),
        };
        Ok(ids.iter().map(row).collect())
    }
}
