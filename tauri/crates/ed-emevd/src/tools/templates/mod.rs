//! Templates (`EmevdTemplatesTool.cs`): ready-made patterns whose fields are filled in, with one value or one for each copy.

mod build;
mod fill;

use std::collections::BTreeSet;
use std::sync::Arc;

use sb_contract::{AppError, Changes, Project, Registry, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_scripts::emevd::ArgRole;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use build::{build, from_lines, make_event, outline};
pub use fill::{build_all, expand, format, keep, repeat_hazards, Fill, FillMode, RepeatHazard};

use fill::MAX_COPIES;

use super::{words, Tools};
use crate::emevd_core::{
    archive_template, edits, load_templates, next_free_id, run, save_template, template_file_name, template_path,
    text_of, ClipLine, EmevdData, EmevdTemplate, EventEdit, Layouts, MapEntity,
};
use crate::ui::{add_lines, map_of, EmevdViews};

pub(super) fn register(r: &mut Registry) {
    r.task("emevd/templates/load", |cx, (): ()| load(&cx));
    r.query("emevd/templates", |project, (): ()| templates(project));
    r.query("emevd/templates/filled", |project, args: FillTemplate| filled(project, &args));
    r.edit("emevd/templates/insert-lines", |project, args: FillTemplate| insert_lines(project, &args));
    r.edit("emevd/templates/insert-events", insert_events);
    r.query("emevd/templates/last-id", last_id);
    r.query("emevd/templates/check-name", |project, name: String| check_name(project, &name));
    r.task("emevd/templates/save", |cx, args: SaveTemplate| save(&cx, &args));
    r.task("emevd/templates/archive", |cx, args: OfTemplate| archive(&cx, args.template));
}

/// The templates of the game and of the project.
#[derive(Default)]
pub(super) struct Loaded(Option<Vec<Entry>>);

#[derive(Clone)]
struct Entry {
    id: u32,
    /// The file of one of the project's own.
    path: Option<VfsPath>,
    template: Arc<EmevdTemplate>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfEmevdTemplate")]
pub struct OfTemplate {
    pub template: u32,
}

/// Those of the project first.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(rename = "EmevdTemplates")]
pub struct TemplateList {
    pub templates: Vec<TemplateInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdTemplateInfo")]
pub struct TemplateInfo {
    pub id: u32,
    pub name: String,
    pub category: String,
    pub description: String,
    /// It is one of the project's own.
    pub own: bool,
    /// `m10_00_00_00 10002800`
    pub source: String,
    /// The link to the source, when its file is here.
    pub link: Option<String>,
    pub lines: usize,
    pub params: usize,
    pub fields: Vec<FieldInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdTemplateField")]
pub struct FieldInfo {
    pub name: String,
    #[ts(type = "\"None\" | \"Entity\" | \"EventFlag\" | \"Param\" | \"Text\" | \"MapId\" | \"MapPart\"")]
    pub role: ArgRole,
    pub role_type: Option<String>,
    /// How it starts.
    pub fill: Fill,
    /// How many arguments it is written to, and in which lines.
    pub uses: usize,
    pub lines: Vec<i32>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "FillEmevdTemplate")]
pub struct FillTemplate {
    pub view: u32,
    pub template: u32,
    /// One for each field.
    pub fills: Vec<Fill>,
    /// Null for any value. Otherwise values that aren't the ID of something in the map of the file are left out. It counts when the
    /// map is open and an entity is filled with a range or a list.
    pub only: Option<OnlyEntities>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "OnlyEmevdEntities")]
pub enum OnlyEntities {
    All,
    Enemies,
    /// `Part: Enemy`
    Kind(String),
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "InsertEmevdTemplate")]
pub struct InsertEvents {
    #[serde(flatten)]
    pub fill: FillTemplate,
    /// Of the first event. The others get the next ones that are free.
    #[ts(type = "number")]
    pub id: i64,
    /// An event for each copy, instead of one with all of them.
    pub per_copy: bool,
}

/// What inserting a template would do. There are no `docs`: it changes with the view, the files and the map.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(rename = "FilledEmevdTemplate")]
pub struct Filled {
    pub version: u32,
    /// Why it can't be inserted.
    pub problem: Option<String>,
    pub copies: usize,
    pub lines: usize,
    /// How many copies were left out, as nothing in the map has their ID.
    pub skipped: usize,
    /// The fields that aren't the same in every copy, with their values.
    pub values: Vec<FilledField>,
    /// Why several copies don't work in one event.
    pub hazards: Vec<RepeatHazard>,
    /// What can be left out. Null when no entity has a range or a list, or the file is of no map.
    pub filter: Option<EntityFilter>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "FilledEmevdField")]
pub struct FilledField {
    pub name: String,
    /// `1000, 1001, 1002, 1003 … 1010`
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EmevdEntityFilter")]
pub struct EntityFilter {
    pub field: String,
    pub map: String,
    /// Null while the map isn't open.
    pub kinds: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SaveEmevdTemplate")]
pub struct SaveTemplate {
    pub view: u32,
    pub name: String,
    /// The selected lines, instead of the whole event.
    pub selected: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "EmevdTemplateIds")]
pub struct Ids {
    pub file: u32,
    /// Of the first event.
    #[ts(type = "number")]
    pub first: i64,
    pub count: u32,
}

#[derive(Debug, Clone, Copy, Serialize, TS)]
#[ts(rename = "LastEmevdTemplateId")]
pub struct LastId {
    #[ts(type = "number")]
    pub id: i64,
}

/// Whether a template can be saved with a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "EmevdTemplateName")]
pub enum TemplateName {
    Free,
    Taken,
    /// Nothing is left of it for a file.
    Empty,
}

/// Reads the templates of the project, and the first time those of the game.
fn load(cx: &TaskContext) -> Result<()> {
    let text = text_of(cx.shared().get::<Localization>());
    let (files, game) = cx.read(|project| {
        let game = EmevdData::of(project)?.catalog.game.clone().unwrap_or_default();
        Ok((project.parts.get::<ProjectModel>()?.files.clone(), game))
    })?;
    let read = load_templates(&files, &game, &text);
    cx.edit(|project| {
        let known = project.parts.get_or_default::<Tools>().templates.0.take().unwrap_or_default();
        let (own, shipped): (Vec<_>, Vec<_>) = known.into_iter().partition(|entry| entry.path.is_some());
        let mut entries = Vec::new();
        for (path, template) in &read.project {
            // The page keeps what was filled in by the id
            let same = own.iter().find(|entry| {
                entry.path.as_ref() == Some(path) && entry.template.fields.len() == template.fields.len()
            });
            let id = same.map_or_else(|| project.new_id(), |entry| entry.id);
            entries.push(Entry { id, path: Some(path.clone()), template: Arc::new(template.clone()) });
        }
        if shipped.is_empty() {
            let new = |template: &EmevdTemplate| Entry {
                id: project.new_id(),
                path: None,
                template: Arc::new(template.clone()),
            };
            entries.extend(read.shipped.iter().map(new));
        }
        entries.extend(shipped);
        project.parts.get_or_default::<Tools>().templates.0 = Some(entries);
        Ok(())
    })
}

fn entries(project: &Project) -> Option<&[Entry]> {
    project.parts.get::<Tools>().ok()?.templates.0.as_deref()
}

fn find(project: &Project, template: u32) -> Result<&Entry> {
    let found = entries(project).unwrap_or_default().iter().find(|entry| entry.id == template);
    found.ok_or_else(|| AppError::not_found("The template is gone"))
}

/// Null until they are read.
fn templates(project: &Project) -> Result<Option<TemplateList>> {
    let data = EmevdData::of(project)?;
    let field = |field: &crate::emevd_core::TemplateField| FieldInfo {
        name: field.name.clone().unwrap_or_default(),
        role: field.role,
        role_type: field.role_type.clone().filter(|of| !of.is_empty()),
        fill: Fill::of(field),
        uses: field.uses.len(),
        lines: field.uses.iter().map(|of| of.line).collect::<BTreeSet<_>>().into_iter().collect(),
    };
    let info = |Entry { id, path, template }: &Entry| {
        let source = template.source.clone().unwrap_or_default();
        let link = match source.split(' ').collect::<Vec<_>>()[..] {
            [file, event] if event.parse::<i64>().is_ok() && data.file_named(file).is_some() => {
                Some(format!("emevd/select/{file}/{event}"))
            }
            _ => None,
        };
        TemplateInfo {
            id: *id,
            name: template.name.clone().unwrap_or_default(),
            category: template.category.clone().unwrap_or_else(|| "Other".to_owned()),
            description: template.description.clone().unwrap_or_default(),
            own: path.is_some(),
            source,
            link,
            lines: template.lines.len(),
            params: template.parameters.len(),
            fields: template.fields.iter().map(field).collect(),
        }
    };
    Ok(entries(project).map(|entries| TemplateList { templates: entries.iter().map(info).collect() }))
}

/// The first field for an entity with a range or a list: its values can be compared with the map.
fn entity_field(template: &EmevdTemplate, fills: &[Fill]) -> Option<usize> {
    let mut fields = template.fields.iter().zip(fills);
    fields.position(|(field, fill)| field.role == ArgRole::Entity && !field.is_float() && fill.is_sequence())
}

type InMap<'p> = (&'p str, Option<&'p [MapEntity]>);

/// The map of the file that the view shows, and what is in it when it is open.
fn map_in_view(project: &Project, view: u32) -> Result<Option<InMap<'_>>> {
    let views = project.parts.get::<EmevdViews>()?;
    let map = views.get(view)?.file(project)?.and_then(map_of);
    Ok(map.map(|map| (map, views.map_names.entities(map))))
}

struct Copies {
    copies: Vec<Vec<f64>>,
    skipped: usize,
}

/// The values for each copy, without those that aren't in the map. The other error is a problem to show.
fn copies_of(project: &Project, args: &FillTemplate, template: &EmevdTemplate) -> Result<Result<Copies, String>> {
    let copies = match expand(template, &args.fills) {
        Ok(copies) => copies,
        Err(problem) => return Ok(Err(problem)),
    };
    let field = entity_field(template, &args.fills);
    let map = map_in_view(project, args.view)?.and_then(|(map, entities)| Some((map, entities?)));
    let (Some(only), Some(field), Some((map, entities))) = (&args.only, field, map) else {
        return Ok(Ok(Copies { copies, skipped: 0 }));
    };
    let is_kind = |entity: &&MapEntity| match only {
        OnlyEntities::All => true,
        OnlyEntities::Enemies => entity.is_enemy,
        OnlyEntities::Kind(kind) => entity.kind == *kind,
    };
    let ids: std::collections::HashSet<_> = entities.iter().filter(is_kind).map(|entity| entity.id).collect();
    let before = copies.len();
    let copies = keep(template, &args.fills, copies, field, |value| ids.contains(&(value as i64)));
    if copies.is_empty() {
        let name = template.fields[field].name.as_deref().unwrap_or_default();
        return Ok(Err(words(project).format("EMEVD_TemplatesTool_Fill_No_Entities", &[&name, &map])));
    }
    Ok(Ok(Copies { skipped: before - copies.len(), copies }))
}

fn filled(project: &Project, args: &FillTemplate) -> Result<Filled> {
    let Entry { template, .. } = find(project, args.template)?;
    let data = EmevdData::of(project)?;
    let field = entity_field(template, &args.fills);
    let map = map_in_view(project, args.view)?;
    let kinds = |entities: &[MapEntity]| {
        let mut kinds: Vec<_> = entities.iter().map(|entity| entity.kind.clone()).collect();
        kinds.sort_by_cached_key(|kind| (kind.to_uppercase(), kind.clone()));
        kinds.dedup();
        kinds
    };
    let filter = field.zip(map).map(|(field, (map, entities))| EntityFilter {
        field: template.fields[field].name.clone().unwrap_or_default(),
        map: map.to_owned(),
        kinds: entities.map(kinds),
    });
    let mut filled = Filled {
        version: project.version(),
        problem: None,
        copies: 0,
        lines: 0,
        skipped: 0,
        values: Vec::new(),
        hazards: Vec::new(),
        filter,
    };
    let Copies { copies, skipped } = match copies_of(project, args, template)? {
        Ok(copies) => copies,
        Err(problem) => return Ok(Filled { problem: Some(problem), ..filled }),
    };
    match build_all(template, &copies) {
        Ok(lines) => filled.lines = lines.len(),
        Err(problem) => filled.problem = Some(problem),
    }
    (filled.copies, filled.skipped) = (copies.len(), skipped);
    if copies.len() > 1 {
        filled.hazards = repeat_hazards(Layouts::new(&data.catalog, false), template);
    }
    // Of an entity that is looked for in the map also its name
    let entities = field.zip(map.and_then(|(_, entities)| entities)).filter(|_| args.only.is_some());
    for (at, (field, _)) in
        template.fields.iter().zip(&args.fills).enumerate().filter(|(_, (_, fill))| fill.mode != FillMode::Value)
    {
        let text = |copy: &Vec<f64>| {
            let value = format(field, copy[at]);
            let of_map = entities.filter(|(field, _)| *field == at).map(|(_, entities)| entities).unwrap_or_default();
            match of_map.iter().find(|entity| entity.id == copy[at] as i64) {
                Some(entity) => format!("{value} ({})", entity.name),
                None => value,
            }
        };
        const SHOWN: usize = 4;
        let join = |copies: &[Vec<f64>]| copies.iter().map(text).collect::<Vec<_>>().join(", ");
        let text = match copies.last() {
            Some(last) if copies.len() > SHOWN + 1 => format!("{} … {}", join(&copies[..SHOWN]), text(last)),
            _ => join(&copies),
        };
        filled.values.push(FilledField { name: field.name.clone().unwrap_or_default(), text });
    }
    Ok(filled)
}

type Ready = (Arc<EmevdTemplate>, Vec<Vec<f64>>, Vec<ClipLine>);

/// The copies and their lines, for an edit.
fn ready(project: &Project, args: &FillTemplate) -> Result<Ready> {
    let template = find(project, args.template)?.template.clone();
    let copies = copies_of(project, args, &template)?.map_err(AppError::invalid)?.copies;
    let lines = build_all(&template, &copies).map_err(AppError::invalid)?;
    Ok((template, copies, lines))
}

/// All copies after the selected lines, as if they were pasted.
fn insert_lines(project: &mut Project, args: &FillTemplate) -> Result<Option<Changes>> {
    add_lines(project, args.view, |project, _| {
        let (template, copies, lines) = ready(project, args)?;
        let name = template.name.as_deref().unwrap_or_default();
        let what = match copies.len() {
            0 | 1 => words(project).format("EMEVD_TemplatesTool_Insert_What", &[&name]),
            count => words(project).format("EMEVD_TemplatesTool_Insert_What_Copies", &[&name, &count]),
        };
        Ok((lines, what))
    })
}

/// New events after the one that the view shows, as one step.
fn insert_events(project: &mut Project, args: InsertEvents) -> Result<Option<Changes>> {
    let view = args.fill.view;
    run(project, view, |project| {
        let (template, copies, lines) = ready(project, &args.fill)?;
        let views = EmevdViews::of(project, view)?;
        let file = views.file(project)?.ok_or_else(|| AppError::invalid("The view shows no file"))?;
        let shown = views.event(project)?.map(|at| at.event.uid);
        let content = file.read()?;
        let events = match args.per_copy {
            false => vec![lines],
            true => {
                copies.iter().map(|copy| build(&template, copy)).collect::<Result<_, _>>().map_err(AppError::invalid)?
            }
        };
        let place = shown.and_then(|shown| content.events().iter().position(|event| event.uid == shown));
        let start = place.map_or(content.events().len(), |place| place + 1);
        let mut step = EventEdit::new(project)?;
        let (mut id, mut first) = (args.id, None);
        for (at, lines) in (start..).zip(&events) {
            if first.is_some() {
                id = next_free_id(content.events().iter().map(|event| event.event().id), id + 1);
            }
            edits::check_id(project, file, None, id)?;
            let event = step.insert_event(file.id, at, make_event(&template, id, lines))?;
            first.get_or_insert(event);
        }
        step.select(first.into_iter().collect(), shown.into_iter().collect());
        let name = template.name.as_deref().unwrap_or_default();
        Ok(step.finish(words(project).format("EMEVD_TemplatesTool_Insert_What", &[&name])))
    })
}

/// The ID that the last of several new events gets.
fn last_id(project: &Project, args: Ids) -> Result<LastId> {
    let content = EmevdData::of(project)?.file(args.file)?.read()?;
    let used: Vec<_> = content.events().iter().map(|event| event.event().id).collect();
    let copies = 1..args.count.min(MAX_COPIES as u32);
    Ok(LastId { id: copies.fold(args.first, |id, _| next_free_id(used.iter().copied(), id + 1)) })
}

fn check_name(project: &Project, name: &str) -> Result<TemplateName> {
    if template_file_name(name).is_none() {
        return Ok(TemplateName::Empty);
    }
    let game = EmevdData::of(project)?.catalog.game.clone().unwrap_or_default();
    let path = template_path(&game, name)?;
    // A path is the same in any case, as on Windows
    let is_taken = entries(project).unwrap_or_default().iter().any(|entry| entry.path.as_ref() == Some(&path));
    Ok(if is_taken { TemplateName::Taken } else { TemplateName::Free })
}

/// Saves lines of the event that the view shows. The answer is the id of the template.
fn save(cx: &TaskContext, args: &SaveTemplate) -> Result<u32> {
    let text = text_of(cx.shared().get::<Localization>());
    let (template, files, game) = cx.read(|project| {
        let words = words(project);
        let name = args.name.trim();
        match check_name(project, name)? {
            TemplateName::Free => {}
            TemplateName::Taken => {
                return Err(AppError::conflict(words.format("EMEVD_TemplatesTool_Save_Exists", &[&name])));
            }
            TemplateName::Empty => return Err(AppError::invalid("The template has no name")),
        }
        let (data, view) = (EmevdData::of(project)?, EmevdViews::of(project, args.view)?);
        let at = view.event(project)?;
        let at = at.ok_or_else(|| AppError::invalid(words.get("EMEVD_TemplatesTool_Save_Need_Event")))?;
        let event = at.event.event();
        let script = data.script(at.content, event);
        let lines = if args.selected { view.selected(at.event) } else { (0..script.lines.len()).collect() };
        if lines.is_empty() {
            return Err(AppError::invalid("There are no lines to save"));
        }
        let mut template = from_lines(&script, &lines, name);
        let (file, id) = (&at.file.name, event.id);
        template.source = Some(format!("{file} {id}"));
        let saved = words.format("EMEVD_TemplatesTool_Saved_Description", &[file, &id, &outline(&script)]);
        template.description = Some(saved);
        let game = data.catalog.game.clone().unwrap_or_default();
        Ok((template, project.parts.get::<ProjectModel>()?.files.clone(), game))
    })?;
    let path = save_template(&files, &game, &template, &text)?;
    load(cx)?;
    cx.read(|project| {
        let saved = entries(project).unwrap_or_default().iter().find(|entry| entry.path.as_ref() == Some(&path));
        saved.map(|entry| entry.id).ok_or_else(|| AppError::internal("The template that was saved can't be read"))
    })
}

fn archive(cx: &TaskContext, template: u32) -> Result<()> {
    let text = text_of(cx.shared().get::<Localization>());
    let (Entry { path, template, .. }, files) =
        cx.read(|project| Ok((find(project, template)?.clone(), project.parts.get::<ProjectModel>()?.files.clone())))?;
    let path = path.ok_or_else(|| AppError::invalid("The template comes with the program"))?;
    archive_template(&files, &path, template.name.as_deref().unwrap_or_default(), &text)?;
    load(cx)
}
