//! Copy, Paste, Export and Import of groups, fields, values and whole files. Package `script-gparam-transfer`
//! (tauri/docs/packages/script-gparam-transfer.md).
//!
//! [`payload`] is what is moved and its JSON, and [`paste`] what it does to the selection. A view keeps what it has read in two
//! places: one for a paste or an import that isn't done yet, and one for the Data Transfer tool.

mod json;
mod paste;
pub(crate) mod payload;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::services::platform::Platform;
use sb_contract::{AppError, ListRow, ListSource, Part, Project, Registry, Result, TaskContext};
use sb_edit::Edit;
use sb_scripts::gparam::Param;
use sb_settings::json::decode;
use sb_settings::localization::Argument;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

pub use paste::Check;
pub use payload::Kind;

use crate::gparam_core::{GparamAnnotations, ValueType};
use crate::ui::values::to_text;
use paste::{apply, check, take, Modes, Target};
use payload::{Items, Payload};

pub fn register(r: &mut Registry) {
    r.task("gparam/transfer/copy", |cx, args: Take| {
        let payload = taken(&cx, args)?;
        to_clipboard(&cx, &payload)
    });
    r.task("gparam/transfer/export", |cx, args: Export| {
        let payload = taken(&cx, Take { view: args.view, kind: args.kind })?;
        to_file(&cx, &payload, &args.path)
    });
    r.task("gparam/transfer/load", |cx, args: Load| load(&cx, args));
    r.query("gparam/transfer/loaded", |project, args: OfLoaded| {
        let loaded = find(project, args.view, args.place);
        Ok(loaded.map(|loaded| loaded.state(&project.shared.get())))
    });
    r.query("gparam/transfer/check", |project, args: CheckArgs| {
        let Some(loaded) = find(project, args.view, args.place) else { return Ok(Check::default()) };
        let target = Target::of_view(project, args.view)?;
        check(project, &loaded.payload, target.as_ref(), modes(project, &loaded.payload, args.mode))
    });
    r.edit("gparam/transfer/apply", apply_loaded);
    r.edit("gparam/transfer/clear", |project, args: OfLoaded| {
        project.parts.get_or_default::<LoadedData>().0.remove(&(args.view, args.place));
        Ok(())
    });
    r.task("gparam/transfer/copy-loaded", |cx, args: OfLoaded| {
        let payload = cx.read(|project| Ok(known(project, args.view, args.place)?.payload.clone()))?;
        to_clipboard(&cx, &payload)
    });
    r.task("gparam/transfer/save-loaded", |cx, args: SaveLoaded| {
        let payload = cx.read(|project| Ok(known(project, args.view, args.place)?.payload.clone()))?;
        to_file(&cx, &payload, &args.path)
    });
    r.list("gparam/transfer/items", Arc::new(ItemList));
}

/// For a view that is closed: the next one can get its number.
pub(crate) fn forget(project: &mut Project, view: u32) {
    project.parts.get_or_default::<LoadedData>().0.retain(|(of, _), _| *of != view);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, TS)]
#[ts(rename = "GparamTransferPlace")]
pub enum Place {
    /// For Paste, Paste Special and Import, until they are done.
    Paste,
    /// What the Data Transfer tool holds.
    Tool,
}

#[derive(Default)]
struct LoadedData(HashMap<(u32, Place), Loaded>);

impl Part for LoadedData {}

struct Loaded {
    id: u32,
    payload: Arc<Payload>,
    /// Such as "the clipboard".
    origin: String,
}

/// Data that was read and not applied yet, or that is held to apply it to several places.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "GparamLoaded")]
pub struct LoadedState {
    /// For the list `gparam/transfer/items`.
    pub id: u32,
    pub kind: Kind,
    /// What it is and where it is from, in several lines.
    pub description: String,
    /// The length of the list. A whole file has its groups in it.
    pub items: usize,
}

impl Loaded {
    fn state(&self, words: &Localization) -> LoadedState {
        LoadedState {
            id: self.id,
            kind: self.payload.kind(),
            description: self.payload.describe(words, &self.origin),
            items: match &self.payload.items {
                Items::File(file, _) => file.params.len(),
                _ => self.payload.count(),
            },
        }
    }
}

fn find(project: &Project, view: u32, place: Place) -> Option<&Loaded> {
    project.parts.get::<LoadedData>().ok()?.0.get(&(view, place))
}

fn known(project: &Project, view: u32, place: Place) -> Result<&Loaded> {
    find(project, view, place)
        .ok_or_else(|| AppError::refused(project.shared.get::<Localization>().get("GPARAM_Transfer_Parse_No_Items")))
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "TakeGparamData")]
pub struct Take {
    pub view: u32,
    pub kind: Kind,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "ExportGparamData")]
pub struct Export {
    pub view: u32,
    pub kind: Kind,
    /// The whole path of the file to write.
    pub path: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "GparamDataSource")]
pub enum From {
    Clipboard,
    File { path: String },
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "LoadGparamData")]
pub struct Load {
    pub view: u32,
    pub place: Place,
    pub from: From,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "GparamLoadedOf")]
pub struct OfLoaded {
    pub view: u32,
    pub place: Place,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "CheckGparamData")]
pub struct CheckArgs {
    pub view: u32,
    pub place: Place,
    /// Of the kind of the data: a value of the setting `GparamEditor_Transfer_*_Mode`, which is taken without one.
    pub mode: Option<i32>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "ApplyGparamData")]
pub struct Apply {
    pub view: u32,
    pub place: Place,
    /// Of the data that the user sees. Other data can have been loaded since.
    pub id: u32,
    pub mode: Option<i32>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SaveGparamData")]
pub struct SaveLoaded {
    pub view: u32,
    pub place: Place,
    /// The whole path of the file to write.
    pub path: String,
}

fn modes(project: &Project, payload: &Payload, mode: Option<i32>) -> Modes {
    let modes = Modes::from_settings(&project.shared.get::<Settings>());
    mode.map_or(modes, |mode| modes.with(payload.kind(), mode))
}

fn taken(cx: &TaskContext, args: Take) -> Result<Payload> {
    cx.read(|project| take(project, Target::of_view(project, args.view)?.as_ref(), args.kind))?
        .map_err(AppError::refused)
}

fn text_of(cx: &TaskContext, payload: &Payload) -> Result<String> {
    let not_finite = || AppError::unsupported(cx.shared().get::<Localization>().get("GPARAM_Transfer_Not_Finite"));
    payload.to_json()?.ok_or_else(not_finite)
}

fn platform(cx: &TaskContext) -> Result<Arc<dyn Platform>> {
    cx.shared().service::<dyn Platform>().ok_or_else(|| AppError::unsupported("This isn't available here"))
}

/// Gives what to say about it, as all of these do.
fn to_clipboard(cx: &TaskContext, payload: &Payload) -> Result<String> {
    platform(cx)?.write_clipboard(&text_of(cx, payload)?)?;
    let words = cx.shared().get::<Localization>();
    let message = words.format("GPARAM_Transfer_Copied", &[&payload.kind().name(&words), &payload.count()]);
    tracing::info!("{message}");
    Ok(message)
}

fn to_file(cx: &TaskContext, payload: &Payload, path: &str) -> Result<String> {
    let text = text_of(cx, payload)?;
    let is_json = Path::new(path).extension().is_some_and(|extension| extension.eq_ignore_ascii_case("json"));
    let path = if is_json { path.to_owned() } else { format!("{path}.json") };
    if !Path::new(&path).is_absolute() {
        return Err(AppError::invalid("The path of the file isn't a whole one"));
    }
    std::fs::write(&path, text).map_err(|error| failed(cx, "GPARAM_Transfer_File_Write_Failed", &path, error))?;
    let words = cx.shared().get::<Localization>();
    let message = words.format("GPARAM_Transfer_File_Written", &[&payload.kind().name(&words), &path]);
    tracing::info!("{message}");
    Ok(message)
}

fn failed(cx: &TaskContext, key: &str, path: &str, error: std::io::Error) -> AppError {
    let message = cx.shared().get::<Localization>().format(key, &[&path]);
    AppError { message: format!("{message} {error}"), ..AppError::from(error) }
}

fn load(cx: &TaskContext, args: Load) -> Result<LoadedState> {
    let words = cx.shared().get::<Localization>();
    let (payload, origin) = match args.from {
        From::Clipboard => {
            let payload = Payload::parse(&platform(cx)?.read_clipboard()?, &words)
                .map_err(|error| words.format("GPARAM_Transfer_Clipboard_Not_Payload", &[&error]));
            (payload, words.get("GPARAM_Transfer_Origin_Clipboard").to_owned())
        }
        From::File { path } => {
            let bytes =
                std::fs::read(&path).map_err(|error| failed(cx, "GPARAM_Transfer_File_Read_Failed", &path, error))?;
            let payload = Payload::parse(&decode(&bytes), &words)
                .map_err(|error| words.format("GPARAM_Transfer_File_Not_Payload", &[&path, &error]));
            let name = Path::new(&path).file_name().unwrap_or_default().to_string_lossy().into_owned();
            (payload, words.format("GPARAM_Transfer_Origin_File", &[&name]))
        }
    };
    let payload = Arc::new(payload.map_err(AppError::refused)?);
    cx.edit(|project| {
        // The view can have been closed meanwhile
        project.parts.get::<crate::ui::GparamViews>()?.get(args.view)?;
        let loaded = Loaded { id: project.new_id(), payload, origin };
        let state = loaded.state(&words);
        project.parts.get_or_default::<LoadedData>().0.insert((args.view, args.place), loaded);
        Ok(state)
    })
}

/// Data for a paste is gone then. The tool still has its own, to apply it elsewhere.
fn apply_loaded(project: &mut Project, args: Apply) -> Result<String> {
    // First a value that is still being dragged gets back the one it had
    project.take_back()?;
    let loaded = known(project, args.view, args.place)?;
    if loaded.id != args.id {
        return Err(AppError::refused(project.shared.get::<Localization>().get("GPARAM_Transfer_Replaced")));
    }
    let payload = loaded.payload.clone();
    let modes = modes(project, &payload, args.mode);
    let target = Target::of_view(project, args.view)?;
    let Check { error, warning, description, .. } = check(project, &payload, target.as_ref(), modes)?;
    if let Some(error) = error {
        return Err(AppError::refused(error));
    }
    apply(project, args.view, Payload::clone(&payload), modes)?;
    if args.place == Place::Paste {
        project.parts.get_or_default::<LoadedData>().0.remove(&(args.view, args.place));
    }
    let description = description.unwrap_or_default();
    tracing::info!("{description}");
    Ok(match warning {
        Some(warning) => format!("{description}\n{warning}"),
        None => description,
    })
}

/// `gparam/transfer/items` with `{ view, place, id }`: what the data holds. The one cell of a row is its text.
struct ItemList;

#[derive(Debug, Deserialize)]
struct ItemArgs {
    view: u32,
    place: Place,
    id: u32,
}

impl ItemList {
    fn find(project: &Project, args: &Json) -> Result<Option<Arc<Payload>>> {
        let args: ItemArgs =
            serde_json::from_value(args.clone()).map_err(|error| AppError::invalid(error.to_string()))?;
        let loaded = find(project, args.view, args.place).filter(|loaded| loaded.id == args.id);
        Ok(loaded.map(|loaded| loaded.payload.clone()))
    }
}

impl ListSource for ItemList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let count = Self::find(project, args)?.map_or(0, |payload| match &payload.items {
            Items::File(file, _) => file.params.len(),
            _ => payload.count(),
        });
        Ok(ListContent { rows: (0..count as u32).collect(), docs: Vec::new() })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let payload = Self::find(project, args)?;
        let labels = Labels::new(project)?;
        let text = |id: u32| payload.as_ref().and_then(|payload| labels.of(payload, id as usize));
        Ok(ids
            .iter()
            .map(|id| text(*id).map_or_else(|| ListRow::gone(*id), |text| ListRow::new(*id, vec![text])))
            .collect())
    }

    fn select(&self, _: &mut Project, _: &Json, _: ListSelection) -> Result<()> {
        Ok(())
    }
}

struct Labels<'a> {
    words: Arc<Localization>,
    notes: &'a GparamAnnotations,
    language: String,
}

impl<'a> Labels<'a> {
    fn new(project: &'a Project) -> Result<Self> {
        let language = project.shared.get::<Settings>().gparam_editor.GparamEditor_Annotation_Language.clone();
        Ok(Self { words: project.shared.get(), notes: project.parts.get()?, language })
    }

    fn of(&self, payload: &Payload, index: usize) -> Option<String> {
        let group = |group: &Param| {
            let name = self.notes.group_name(&self.language, &group.key);
            self.words.format("GPARAM_Transfer_Panel_Item_Group", &[&name, &group.key, &group.fields.len()])
        };
        Some(match &payload.items {
            Items::File(file, _) => group(file.params.get(index)?),
            Items::Groups(groups) => group(groups.get(index)?),
            Items::Fields(fields) => {
                let field = fields.get(index)?;
                // The name depends on the group, which older exports don't have
                let name = payload
                    .source
                    .group
                    .as_ref()
                    .map_or(&*field.key, |group| self.notes.field_name(&self.language, group, &field.key));
                let (value_type, rows) = ValueType::from_file(field.values.clone());
                let args: [&dyn Argument; 4] = [&name, &field.key, &value_type.label(), &rows.len()];
                self.words.format("GPARAM_Transfer_Panel_Item_Field", &args)
            }
            Items::Values(_, rows) => {
                let row = rows.get(index)?;
                self.words.format("GPARAM_Transfer_Panel_Item_Value", &[&row.id, &to_text(&row.value)])
            }
        })
    }
}
