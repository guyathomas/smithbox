//! The list of params (`ParamListWindow.cs`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{AppError, DocId, ListRow, ListSource, Part, Project, Registry, Result, TaskContext, VanillaStatus};
use sb_core::app_host;
use sb_edit::Edit;
use sb_io::SoulsFile;
use sb_project::vfs::{ProjectFiles, VfsPath, WriteOptions};
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::{filter_changed, parsed, pins_changed};
use crate::assets::{ParamAssets, ParamCategory};
use crate::bank::{version_text, Against, ParamBanks, ParamDoc, StayParam};
use crate::edit_core::ParamViews;
use crate::search_engine::ParamSearch;

pub fn register(r: &mut Registry) {
    r.list("param/params", Arc::new(ParamList));
    r.query("param/params/panel", panel);
    r.edit("param/params/search", search);
    r.edit("param/params/pin", pin);
    r.edit("param/params/names-answered", names_answered);
    r.task("param/params/export", |cx, args: ExportParam| export(&cx, args.param));
}

/// The searches for params, by view.
#[derive(Default)]
struct Searches(HashMap<u32, String>);

impl Part for Searches {}

fn search_of(project: &Project, view: u32) -> String {
    let searches = project.parts.get::<Searches>().ok();
    searches.and_then(|searches| searches.0.get(&view)).cloned().unwrap_or_default()
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "ParamsOf")]
pub struct Of {
    pub view: u32,
}

/// What is shown beside the list of params. It changes with every `view-changed` of the view, with its `docs` and with the
/// settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ParamsPanel {
    /// On first open, offer to import the built-in row names in the configured language.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name_prompt: Option<RowNamePrompt>,
    pub search: String,
    /// Why the search doesn't work. Then every param is shown.
    pub search_error: Option<String>,
    /// How many params pass the search.
    pub found: usize,
    pub total: usize,
    /// The game version of the params, such as `1.16.0.1000`.
    pub game_version: Option<String>,
    /// Whether the game's own params are of a newer version.
    pub is_old: bool,
    /// Those of the project. Only Dark Souls III has them.
    pub stay_params: Vec<DocId>,
    pub has_far_models: bool,
    /// The names of the pinned params that the project has.
    pub pins: Vec<String>,
    /// The param or stay param that the view shows.
    pub active: Option<DocId>,
    /// The occurrence chosen in the main list if the same param is in several categories.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub active_copy: Option<u32>,
    pub category_revision: u32,
    pub version: u32,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct RowNamePrompt {
    pub language: String,
    pub label: String,
}

fn name_prompt(project: &Project) -> Result<Option<RowNamePrompt>> {
    if app_host::descriptor(project)?.imported_param_row_names {
        return Ok(None);
    }
    let settings = project.shared.get::<Settings>();
    let language = &settings.param_editor.ParamEditor_Import_Language;
    let languages = &project.parts.get::<ParamAssets>()?.row_name_languages;
    let Some(found) = languages.iter().find(|entry| &entry.name == language) else { return Ok(None) };
    let words = project.shared.get::<Localization>();
    let label = if words.has(&found.key) { words.get(&found.key) } else { language };
    Ok(Some(RowNamePrompt { language: language.clone(), label: label.to_owned() }))
}

/// Both an explicit skip and a successful import end the prompt for this project.
fn names_answered(project: &mut Project, (): ()) -> Result<()> {
    app_host::edit_descriptor(project, |descriptor| descriptor.imported_param_row_names = true)?;
    for (view, _) in project.parts.get::<ParamViews>()?.open_views() {
        filter_changed(project, view);
    }
    Ok(())
}

fn panel(project: &Project, args: Of) -> Result<ParamsPanel> {
    let banks = project.parts.get::<ParamBanks>()?;
    let view = project.parts.get::<ParamViews>()?.get(args.view)?;
    let bank = &banks.primary;
    let search = search_of(project, args.view);
    let (found, search_error) = found(project, args.view, &search)?;
    let version = bank.version();
    let ids = project.parts.get::<ParamListIds>()?;
    let active = view.stay().or(view.param());
    let active_copy = ids.rows.lock().chosen(args.view, active);
    Ok(ParamsPanel {
        name_prompt: if bank.docs().len() == 0 { None } else { name_prompt(project)? },
        search,
        search_error,
        found: found.len(),
        total: bank.docs().len(),
        game_version: (version != 0).then(|| version_text(version).unwrap_or_else(|| version.to_string())),
        is_old: version != 0 && version < banks.vanilla.version(),
        stay_params: bank.stay_params().iter().map(|stay| stay.id).collect(),
        has_far_models: bank.docs().any(is_far_model),
        pins: pinned(project)?.into_iter().map(|doc| doc.name.clone()).collect(),
        active,
        active_copy,
        category_revision: ids.revision,
        version: project.version(),
        docs: bank.docs().map(|doc| doc.id).collect(),
    })
}

/// The params that pass a search, in the order of the bank. All of them when it doesn't work.
fn found(project: &Project, view: u32, search: &str) -> Result<(Vec<DocId>, Option<String>)> {
    let bank = &project.parts.get::<ParamBanks>()?.primary;
    let pins = if project.shared.get::<Settings>().param_editor.Param_PinGroups_ShowOnlyPinnedParams {
        Some(pinned(project)?.into_iter().map(|doc| doc.id).collect::<HashSet<_>>())
    } else {
        None
    };
    let all = || bank.docs().map(|doc| doc.id).filter(|id| pins.as_ref().is_none_or(|set| set.contains(id)));
    if search.trim().is_empty() {
        return Ok((all().collect(), None));
    }
    Ok(match ParamSearch::parse(search, true).run(project, view) {
        // It finds the params of other projects too
        Ok(found) => {
            let found: HashSet<_> = found.into_iter().collect();
            (all().filter(|doc| found.contains(doc)).collect(), None)
        }
        Err(error) => (all().collect(), Some(error.message)),
    })
}

fn pinned(project: &Project) -> Result<Vec<&ParamDoc>> {
    let bank = &project.parts.get::<ParamBanks>()?.primary;
    let mut seen = HashSet::new();
    let pins = app_host::descriptor(project)?;
    let docs = pins.pinned_params.iter().filter_map(|name| bank.get(name));
    Ok(docs.filter(|doc| seen.insert(doc.id)).collect())
}

/// Sekiro's `<map>_farmodel`.
fn is_far_model(doc: &ParamDoc) -> bool {
    doc.name.ends_with("_farmodel")
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SearchParams {
    pub view: u32,
    pub text: String,
}

fn search(project: &mut Project, args: SearchParams) -> Result<()> {
    project.parts.get::<ParamViews>()?.get(args.view)?;
    project.parts.get_or_default::<Searches>().0.insert(args.view, args.text);
    filter_changed(project, args.view);
    Ok(())
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct PinParam {
    /// The name of the param.
    pub param: String,
    pub pinned: bool,
}

fn pin(project: &mut Project, args: PinParam) -> Result<()> {
    app_host::edit_descriptor(project, |descriptor| {
        let pins = &mut descriptor.pinned_params;
        match args.pinned {
            true if pins.contains(&args.param) => {}
            true => pins.push(args.param),
            false => pins.retain(|pin| *pin != args.param),
        }
    })?;
    pins_changed(project)
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct ExportParam {
    pub param: DocId,
}

/// Writes `param/<name>.param` into the project. The answer is where, in the project.
fn export(cx: &TaskContext, param: DocId) -> Result<String> {
    let (files, path, param, options) = cx.read(|project| {
        let doc = project.parts.get::<ParamBanks>()?.doc(param);
        let doc = doc.ok_or_else(|| AppError::not_found("The param isn't open any more"))?;
        let settings = project.shared.get::<Settings>();
        let options = WriteOptions {
            prev: settings.project.Project_Enable_Backup_Saves,
            backup: settings.project.Project_Enable_Comprehensive_Backups,
        };
        let path = VfsPath::new(&format!("param/{}.param", doc.name))?;
        Ok((project.parts.get::<ProjectFiles>()?.clone(), path, doc.param().clone(), options))
    })?;
    let data = param.to_bytes()?;
    cx.check()?;
    files.write(&path, &data, &options)?;
    let words = cx.shared().get::<Localization>();
    tracing::info!("{}", words.format("PARAM_ParamWindow_ExportParam_Log", &[&path.as_str()]));
    Ok(path.as_str().to_owned())
}

/// The arguments of the list `param/params`. The cells of a param are its name as shown, its name, its type and its
/// description; those of a heading its text.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct ListArgs {
    view: u32,
    search: String,
    /// The headings whose params are hidden.
    closed: HashSet<u32>,
    /// Only the pinned params, whatever the search is.
    pinned: bool,
}

struct ParamList;

/// Row IDs are unique within a project. Keep them across searches and new views,
/// and discard them along with the bank when it is reloaded.
#[derive(Default)]
pub(crate) struct ParamListIds {
    pub revision: u32,
    rows: Mutex<ExtraRows>,
}

impl Part for ParamListIds {}

#[derive(Default)]
struct ExtraRows {
    headings: Vec<(Heading, u32)>,
    copies: HashMap<(u32, DocId), u32>,
    originals: HashMap<u32, DocId>,
    /// View to the last selected occurrence. Pinned lists show only the document.
    cursor: HashMap<u32, u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Heading {
    Category(String),
    General,
    Stay,
    FarModels,
}

struct Group {
    heading: Option<Heading>,
    params: Vec<DocId>,
}

fn groups(project: &Project, args: &ListArgs) -> Result<Vec<Group>> {
    let bank = &project.parts.get::<ParamBanks>()?.primary;
    let settings = &project.shared.get::<Settings>().param_editor;
    let pins: Vec<_> = pinned(project)?.into_iter().map(|doc| doc.id).collect();
    if args.pinned {
        return Ok(vec![Group { heading: None, params: pins }]);
    }
    let (found, _) = found(project, args.view, &args.search)?;
    let found: HashSet<_> = found.into_iter().collect();
    if settings.Param_PinGroups_ShowOnlyPinnedParams {
        let params = pins.into_iter().filter(|id| found.contains(id)).collect();
        return Ok(vec![Group { heading: None, params }]);
    }
    let mut docs: Vec<_> = bank.docs().filter(|doc| found.contains(&doc.id)).collect();
    if settings.ParamEditor_Param_List_Sort_Alphabetically {
        docs.sort_by(|a, b| {
            let key = |doc: &ParamDoc| doc.name.to_lowercase();
            key(a).cmp(&key(b)).then_with(|| a.name.cmp(&b.name))
        });
    }
    let mut groups = Vec::new();
    // In a list of their own unless the setting is off
    if !settings.ParamEditor_Param_List_Pinned_Stay_Visible && !pins.is_empty() {
        docs.retain(|doc| !pins.contains(&doc.id));
        groups.push(Group { heading: None, params: pins });
    }
    let (far_models, docs): (Vec<_>, Vec<_>) = docs.into_iter().partition(|doc| is_far_model(doc));

    let assets = project.parts.get::<ParamAssets>()?;
    let ids = |docs: Vec<&ParamDoc>| docs.into_iter().map(|doc| doc.id).collect::<Vec<_>>();
    if settings.ParamEditor_Param_List_Display_Categories && !assets.categories.is_empty() {
        let categories = || assets.categories.iter();
        let assigned: HashSet<_> = categories().flat_map(|(_, category)| &category.params).collect();
        let (rest, general): (Vec<_>, Vec<_>) = docs.into_iter().partition(|doc| assigned.contains(&doc.name));
        let take = |(key, category): (&String, &ParamCategory)| {
            let params = rest.iter().filter(|doc| category.params.contains(&doc.name)).map(|doc| doc.id).collect();
            Group { heading: Some(Heading::Category(key.clone())), params }
        };
        groups.extend(categories().filter(|(_, category)| category.force_top).map(take));
        groups.push(Group { heading: Some(Heading::General), params: ids(general) });
        let is_normal = |category: &ParamCategory| !category.force_top && !category.force_bottom;
        groups.extend(categories().filter(|(_, category)| is_normal(category)).map(take));
        let is_last = |category: &ParamCategory| !category.force_top && category.force_bottom;
        groups.extend(categories().filter(|(_, category)| is_last(category)).map(take));
    } else {
        groups.push(Group { heading: None, params: ids(docs) });
    }
    if settings.ParamEditor_Param_List_Display_StayParams {
        let params = bank.stay_params().iter().map(|stay| stay.id).collect();
        groups.push(Group { heading: Some(Heading::Stay), params });
    }
    if settings.ParamEditor_Param_List_Display_FarModelParams {
        groups.push(Group { heading: Some(Heading::FarModels), params: ids(far_models) });
    }
    groups.retain(|group| !group.params.is_empty());
    Ok(groups)
}

impl ExtraRows {
    fn heading_id(&mut self, project: &Project, heading: Heading) -> u32 {
        if let Some((_, id)) = self.headings.iter().find(|(other, _)| *other == heading) {
            return *id;
        }
        let id = project.new_id();
        self.headings.push((heading, id));
        id
    }

    fn copy(&mut self, project: &Project, group: u32, doc: DocId) -> u32 {
        *self.copies.entry((group, doc)).or_insert_with(|| {
            let id = project.new_id();
            self.originals.insert(id, doc);
            id
        })
    }

    fn heading(&self, id: u32) -> Option<Heading> {
        self.headings.iter().find(|(_, other)| *other == id).map(|(heading, _)| heading.clone())
    }

    fn doc(&self, row: u32) -> DocId {
        self.originals.get(&row).copied().unwrap_or(DocId(row))
    }

    fn chosen(&self, view: u32, active: Option<DocId>) -> Option<u32> {
        let row = *self.cursor.get(&view)?;
        (self.doc(row) == active?).then_some(row)
    }
}

/// What the rows of the list need of the project.
struct Texts<'a> {
    project: &'a Project,
    banks: &'a ParamBanks,
    assets: &'a ParamAssets,
    settings: Arc<Settings>,
}

impl Texts<'_> {
    fn heading(&self, heading: &Heading) -> String {
        let words = self.project.shared.get::<Localization>();
        match heading {
            Heading::Category(key) => {
                let language = &self.settings.param_editor.ParamEditor_Annotation_Language;
                let name = self.assets.categories.get(key).map_or("", |category| category.name(language));
                if name.is_empty() { key } else { name }.to_owned()
            }
            Heading::General => words.get("PARAM_ParamWindow_Category_General").to_owned(),
            Heading::Stay => words.get("PARAM_ParamWindow_Category_StayParams").to_owned(),
            Heading::FarModels => words.get("PARAM_ParamWindow_Category_FarModelParams").to_owned(),
        }
    }

    fn cells(&self, id: DocId, name: &str, param_type: &str) -> Vec<String> {
        let settings = &self.settings.param_editor;
        let mut shown = name;
        if settings.ParamEditor_Param_List_Display_Community_Names {
            let names = self.assets.meta(param_type).map_or(&[][..], |meta| &meta.display_names);
            shown = names.iter().find(|other| other.param == name).map_or(name, |other| &other.name);
        }
        let mark = if self.project.documents().is_unsaved(id) { "*" } else { "" };
        let about = self.assets.param_annotation(param_type, &settings.ParamEditor_Annotation_Language);
        let about = about.map(|about| about.description.clone()).unwrap_or_default();
        vec![format!("{shown}{mark}"), name.to_owned(), param_type.to_owned(), about]
    }

    fn param(&self, doc: &ParamDoc) -> ListRow {
        let is_changed = !self.banks.changed_rows(doc.id, Against::Vanilla).is_empty();
        ListRow {
            vanilla: if is_changed { VanillaStatus::Modified } else { VanillaStatus::Unchanged },
            ..ListRow::new(doc.id.0, self.cells(doc.id, &doc.name, doc.param().param_type.as_deref().unwrap_or("")))
        }
    }

    fn stay(&self, stay: &StayParam) -> ListRow {
        let game = self.banks.vanilla.stay_params().iter().find(|other| other.name == stay.name);
        let vanilla = match game {
            Some(game) if game.data() == stay.data() => VanillaStatus::Unchanged,
            Some(_) => VanillaStatus::Modified,
            None => VanillaStatus::NoVanilla,
        };
        ListRow { vanilla, ..ListRow::new(stay.id.0, self.cells(stay.id, &stay.name, &stay.def().param_type)) }
    }
}

impl ListSource for ParamList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: ListArgs = parsed(args)?;
        let mut rows = Vec::new();
        let groups = groups(project, &args)?;
        let mut seen = HashSet::new();
        let mut extra = project.parts.get::<ParamListIds>()?.rows.lock();
        for group in groups {
            let mut section = 0;
            if let Some(heading) = group.heading {
                let id = extra.heading_id(project, heading);
                rows.push(id);
                if args.closed.contains(&id) {
                    continue;
                }
                section = id;
            }
            for param in group.params {
                rows.push(if seen.insert(param) { param.0 } else { extra.copy(project, section, param) });
            }
        }
        if !args.pinned && extra.cursor.get(&args.view).is_some_and(|row| !rows.contains(row)) {
            extra.cursor.remove(&args.view);
        }
        let bank = &project.parts.get::<ParamBanks>()?.primary;
        let docs = bank.docs().map(|doc| doc.id).chain(bank.stay_params().iter().map(|stay| stay.id)).collect();
        Ok(ListContent { rows, docs })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: ListArgs = parsed(args)?;
        let texts = Texts {
            project,
            banks: project.parts.get::<ParamBanks>()?,
            assets: project.parts.get::<ParamAssets>()?,
            settings: project.shared.get::<Settings>(),
        };
        let view = project.parts.get::<ParamViews>()?.get(args.view)?;
        let shown = view.stay().or(view.param());
        let extra = project.parts.get::<ParamListIds>()?.rows.lock();
        let copy = extra.chosen(args.view, shown).filter(|_| !args.pinned);
        let row = |id: &u32| {
            let original = extra.doc(*id);
            let mut row = if let Some(doc) = texts.banks.doc(original) {
                texts.param(doc)
            } else if let Some(stay) = texts.banks.stay_param(*id) {
                texts.stay(stay)
            } else if let Some(heading) = extra.heading(*id) {
                let open = Some(!args.closed.contains(id));
                return ListRow { heading: true, open, ..ListRow::new(*id, vec![texts.heading(&heading)]) };
            } else {
                return ListRow::gone(*id);
            };
            if original.0 != *id {
                // Marks and context actions use the document ID, not this occurrence's row ID.
                row.cells.push(original.0.to_string());
                row.id = *id;
            }
            row.selected = shown == Some(original);
            row.active = row.selected && *id == copy.unwrap_or(original.0);
            row
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let args: ListArgs = parsed(args)?;
        let Some(row) = selection.active.or(selection.ids.first().copied()) else { return Ok(()) };
        let param = project.parts.get::<ParamListIds>()?.rows.lock().doc(row);
        let banks = project.parts.get::<ParamBanks>()?;
        let is_stay = banks.stay_param(param.0).is_some();
        if !is_stay && banks.doc(param).is_none() {
            return Ok(()); // a heading
        }
        let view = project.parts.get::<ParamViews>()?.get(args.view)?;
        let already_selected = view.stay().or(view.param()) == Some(param);
        let ids = project.parts.get_mut::<ParamListIds>()?.rows.get_mut();
        let before = ids.cursor.remove(&args.view);
        let after = (row != param.0).then_some(row);
        if let Some(copy) = after {
            ids.cursor.insert(args.view, copy);
        }
        if already_selected && before != after {
            filter_changed(project, args.view);
        }
        ParamViews::update(project, args.view, |view| match is_stay {
            true => view.select_stay(param),
            false => view.select_param(param),
        })?;
        ParamViews::activate(project, args.view)
    }
}
