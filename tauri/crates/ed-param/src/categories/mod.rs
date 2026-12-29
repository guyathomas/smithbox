//! Project categories for the Param list. Each Save commits one category to the folder
//! read by both editors. A legacy C# export can be previewed and imported as a group.

mod files;

use std::sync::Arc;

use parking_lot::Mutex;
use sb_contract::{AppError, Part, Registry, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{ProjectFiles, Text, VfsPath};
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::assets::{bundled_categories, visible_categories, ParamAssets, ParamCategory};
use crate::bank::{text_of, ParamBanks};
use crate::ui_shell_lists::pins_changed;
use files::Catalog;

pub fn register(r: &mut Registry) {
    r.task("param/categories/load", |cx, (): ()| run(&cx, None));
    r.task("param/categories/change", |cx, change: Change| run(&cx, Some(change)));
}

#[derive(Debug, Default)]
struct CategoryWrites(Arc<Mutex<()>>);
impl Part for CategoryWrites {}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize, TS)]
#[ts(rename = "ParamCategoryPosition")]
enum Position {
    Top,
    Normal,
    Bottom,
}

#[derive(Debug, Serialize, TS)]
#[ts(rename = "ParamCategoryItem")]
struct Item {
    key: String,
    name: String,
    params: Vec<String>,
    position: Position,
    custom: bool,
}

impl Item {
    fn of(entry: &ParamCategory, language: &str, custom: bool) -> Self {
        let position = match (entry.force_top, entry.force_bottom) {
            (true, _) => Position::Top,
            (_, true) => Position::Bottom,
            _ => Position::Normal,
        };
        Self {
            key: entry.key.clone(),
            name: entry.name(language).to_owned(),
            params: entry.params.clone(),
            position,
            custom,
        }
    }
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ParamCategoryList")]
struct Panel {
    revision: String,
    language: String,
    items: Vec<Item>,
    params: Vec<String>,
    legacy: Vec<Item>,
    legacy_problem: Option<String>,
    project_files: u32,
    additions: bool,
    overrides: bool,
    display: bool,
}

#[derive(Debug, Deserialize, TS)]
#[ts(rename = "ParamCategoryChange")]
struct Change {
    revision: String,
    action: Action,
}

#[derive(Debug, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "ParamCategoryAction")]
enum Action {
    Save { key: Option<String>, name: String, params: Vec<String>, position: Position },
    Delete { key: String },
    Restore,
    Import,
}

struct Context {
    files: ProjectFiles,
    root: VfsPath,
    language: String,
    additions: bool,
    overrides: bool,
    bundled: Vec<ParamCategory>,
    text: Text,
}

impl Context {
    fn changed(&self) -> AppError {
        AppError::conflict((self.text)("PARAM_Category_Changed", &[]))
    }

    fn invalid(&self, key: &str) -> AppError {
        AppError::invalid((self.text)(key, &[]))
    }

    fn categories(&self, catalog: &Catalog) -> indexmap::IndexMap<String, ParamCategory> {
        let project = catalog.entries().filter(|_| self.additions);
        let base = self.bundled.iter().filter(|_| !self.overrides);
        visible_categories(project.chain(base).cloned())
    }
}

/// Serialize disk operations for this tool, without holding a project lock over I/O.
fn run(cx: &TaskContext, change: Option<Change>) -> Result<Panel> {
    let lock = cx.edit(|project| Ok(project.parts.get_or_default::<CategoryWrites>().0.clone()))?;
    let _writing = lock.lock();
    cx.check()?;
    let (game, files, mut params) = cx.read(|project| {
        let model = project.parts.get::<ProjectModel>()?;
        project.parts.get::<ParamAssets>()?;
        let params: Vec<_> = project.parts.get::<ParamBanks>()?.primary.docs().map(|doc| doc.name.clone()).collect();
        Ok((model.descriptor.project_type, model.files.clone(), params))
    })?;
    let text = text_of(cx.shared().get::<Localization>());
    let settings = cx.shared().get::<Settings>();
    let settings = &settings.param_editor;
    let ctx = Context {
        files,
        root: VfsPath::new(&format!(".smithbox/Assets/PARAM/{}", game.folder()))?,
        language: settings.ParamEditor_Annotation_Language.clone(),
        additions: settings.Param_Editor_Enable_Param_Category_Addition,
        overrides: settings.Param_Editor_Enable_Param_Category_Override,
        bundled: bundled_categories(game, &text),
        text,
    };
    let mut catalog = Catalog::read(&ctx)?;
    if let Some(change) = change {
        if change.revision != catalog.revision {
            return Err(ctx.changed());
        }
        cx.check()?;
        catalog.apply(&ctx, change.action)?;
        catalog = Catalog::read(&ctx)?;
    }
    params.sort();
    let categories = ctx.categories(&catalog);
    let items = categories.values().map(|entry| Item::of(entry, &ctx.language, catalog.has(&entry.key))).collect();
    let legacy = catalog.legacy.iter().map(|entry| Item::of(entry, &ctx.language, catalog.has(&entry.key))).collect();
    cx.edit(|project| {
        let active = &mut project.parts.get_mut::<ParamAssets>()?.categories;
        if !active.iter().eq(categories.iter()) {
            *active = categories;
            project.parts.get_or_default::<crate::ui_shell_lists::ParamListIds>().revision = project.new_id();
            pins_changed(project)?;
        }
        Ok(())
    })?;
    Ok(Panel {
        project_files: catalog.count(),
        revision: catalog.revision,
        items,
        params,
        legacy,
        legacy_problem: catalog.legacy_problem,
        additions: ctx.additions,
        overrides: ctx.overrides,
        display: settings.ParamEditor_Param_List_Display_Categories,
        language: ctx.language,
    })
}
