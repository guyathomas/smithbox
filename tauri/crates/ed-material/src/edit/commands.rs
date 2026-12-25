use sb_contract::{AppError, Changes, DocId, Project, Registry, Result};
use sb_edit::Edit;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::files::{named, NameUse};
use super::{
    add_missing, delete, duplicate, fix_key, history, import, name_problem, paste_entry, paste_over, rename,
    restore_entries, revert, revert_entry, set_texture, unique_name, EditMaterials, MaterialViews, PropertySearch,
    SearchedList,
};
use crate::bank::{gone, MaterialBank};
use crate::material::{short_name, EntryList, Field, MaterialKinds, MaterialSource};
use crate::props::PropertySection;

pub fn register(r: &mut Registry) {
    r.query("material/views", views);
    r.query("material/view/state", state);
    r.edit("material/view/open", |project, (): ()| MaterialViews::open(project));
    r.edit("material/view/close", |project, args: OfView| MaterialViews::close(project, args.view));
    r.edit("material/view/activate", |project, args: OfView| MaterialViews::activate(project, args.view));
    r.edit("material/view/select-source", |project, args: SelectSource| {
        MaterialViews::update(project, args.view, |view| view.select_source(args.source))
    });
    r.edit("material/view/select-binder", select_binder);
    r.edit("material/view/select-file", select_file);
    r.edit("material/view/search", |project, args: Search| {
        MaterialViews::update(project, args.view, |view| view.set_search(args.section, &args.search))
    });
    r.edit("material/view/search-list", |project, args: SearchList| {
        MaterialViews::update(project, args.view, |view| view.set_list_search(args.list, args.search))
    });
    r.edit("material/view/show-kinds", |project, args: ShowKinds| {
        MaterialViews::update(project, args.view, |view| view.set_kinds(MaterialKinds::named(&args.kinds)))
    });

    r.query("material/file/unique-name", |project, args: OfFile| {
        unique_name(project.parts.get::<MaterialBank>()?, args.file)
    });
    r.query("material/file/name-problem", |project, args: CheckName| {
        name_problem(project, args.file, &args.name, args.usage)
    });
    r.edit("material/file/duplicate", |project, args: NameFile| {
        run(project, args.view, |project| duplicate(project, args.view, args.file, &args.name).map(Some))
    });
    r.edit("material/file/rename", |project, args: NameFile| {
        run(project, args.view, |project| rename(project, args.file, &args.name))
    });
    r.edit("material/file/delete", |project, args: InView| {
        run(project, args.view, |project| delete(project, args.file).map(Some))
    });
    r.edit("material/file/revert", |project, args: InView| {
        run(project, args.view, |project| revert(project, args.file))
    });
    r.edit("material/file/paste", |project, args: PasteFile| {
        let changes = run(project, args.view, |project| paste_over(project, args.file, &args.text).map(Some))?;
        let name = named(project, args.file)?.1;
        tracing::info!("{}", project.shared.get::<Localization>().format("MAT_Transfer_Pasted", &[&name]));
        Ok(changes)
    });

    r.edit("material/entry/paste", |project, args: PasteEntry| {
        run(project, args.view, |project| {
            paste_entry(project, args.file, args.list, args.index, args.over, &args.text).map(Some)
        })
    });
    r.edit("material/entry/revert", |project, args: OfEntry| {
        run(project, args.view, |project| revert_entry(project, args.file, args.list, args.index))
    });
    r.edit("material/entry/set-texture", |project, args: SetTexture| {
        run(project, args.view, |project| set_texture(project, args.file, args.index, &args.texture))
    });
    r.edit("material/entry/fix-key", |project, args: FixKey| {
        let field: Field = args.path.parse().map_err(|()| AppError::invalid("This is no field of a material"))?;
        run(project, args.view, |project| fix_key(project, args.file, field))
    });
    r.edit("material/entries/restore", |project, args: InView| {
        run(project, args.view, |project| restore_entries(project, args.file))
    });
    r.edit("material/entries/add-missing", |project, args: InView| {
        run(project, args.view, |project| add_missing(project, args.file))
    });
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfView {
    pub view: u32,
}

/// A material file.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfFile {
    pub file: u32,
}

/// A material file, and the view whose history gets the edit.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct InView {
    pub view: u32,
    pub file: u32,
}

/// An open view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MaterialViewInfo")]
pub struct ViewInfo {
    pub view: u32,
    /// The one that links use.
    pub active: bool,
    /// The short name of the selected material.
    pub shown: Option<String>,
}

/// What a view shows. It changes with every `view-changed` of the view, and with its `docs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "MaterialViewState")]
pub struct ViewState {
    pub view: u32,
    pub source: MaterialSource,
    /// The kinds that the project has binders of. A tab for the others would be empty.
    pub sources: Vec<MaterialSource>,
    pub binder: Option<DocId>,
    pub binder_name: Option<String>,
    pub file: Option<u32>,
    /// The name of the file in the binder, a whole path.
    pub key: Option<String>,
    pub short_name: Option<String>,
    pub parameter_search: PropertySearch,
    pub texture_search: PropertySearch,
    pub container_search: PropertySearch,
    pub file_search: PropertySearch,
    /// Only materials that are all of these are listed. Their texts are `MAT_Kind_<kind>`.
    pub kinds: Vec<String>,
    /// All that there are, in their order.
    pub all_kinds: Vec<String>,
    pub version: u32,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct SelectSource {
    pub view: u32,
    pub source: MaterialSource,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct SelectBinder {
    pub view: u32,
    pub binder: DocId,
}

/// For the search above the properties.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SearchProperties")]
pub struct Search {
    pub view: u32,
    /// Null for the parameters and the textures.
    pub section: Option<PropertySection>,
    #[serde(flatten)]
    pub search: PropertySearch,
}

/// For the search above a list.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SearchMaterialList")]
pub struct SearchList {
    pub view: u32,
    pub list: SearchedList,
    #[serde(flatten)]
    pub search: PropertySearch,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "ShowMaterialKinds")]
pub struct ShowKinds {
    pub view: u32,
    pub kinds: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct CheckName {
    pub file: u32,
    /// The short name, as it was typed.
    pub name: String,
    pub usage: NameUse,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct NameFile {
    pub view: u32,
    pub file: u32,
    /// The short name.
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct PasteFile {
    pub view: u32,
    pub file: u32,
    /// What `material/file/json` gave.
    pub text: String,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfEntry {
    pub view: u32,
    pub file: u32,
    pub list: EntryList,
    pub index: usize,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct PasteEntry {
    pub view: u32,
    pub file: u32,
    pub list: EntryList,
    /// The entry comes to be here. One behind the end is the end.
    pub index: usize,
    /// In place of the entry that is there.
    pub over: bool,
    /// What `material/entry/json` gave.
    pub text: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SetTexture {
    pub view: u32,
    pub file: u32,
    /// Of the sampler or texture.
    pub index: usize,
    /// The name of the texture.
    pub texture: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct FixKey {
    pub view: u32,
    pub file: u32,
    /// The path of the row that has the key, `Key` or `Params[3].Key`.
    pub path: String,
}

/// Does an edit in the history of a view. Null when there was nothing to do.
fn run(
    project: &mut Project,
    view: u32,
    action: impl FnOnce(&Project) -> Result<Option<EditMaterials>>,
) -> Result<Option<Changes>> {
    project.parts.get::<MaterialViews>()?.get(view)?;
    // Before the action is made, or it takes a value that is only shown for the old one
    project.take_back()?;
    let action = action(project)?;
    action.map(|action| project.execute(history(view), Box::new(action))).transpose()
}

/// Reads no file: that is what `material/file/import` does before.
pub(crate) fn import_text(project: &mut Project, view: u32, near: u32, text: &str) -> Result<Option<Changes>> {
    run(project, view, |project| import(project, view, near, text).map(Some))
}

fn views(project: &Project, (): ()) -> Result<Vec<ViewInfo>> {
    let (views, bank) = (project.parts.get::<MaterialViews>()?, project.parts.get::<MaterialBank>()?);
    let info = |(number, view): (u32, &super::MaterialView)| ViewInfo {
        view: number,
        active: number == views.active(),
        shown: view.selection().file.and_then(|file| Some(short_name(&bank.find(file)?.2.key).to_owned())),
    };
    Ok(views.open_views().map(info).collect())
}

fn state(project: &Project, args: OfView) -> Result<ViewState> {
    let view = project.parts.get::<MaterialViews>()?.get(args.view)?;
    let bank = project.parts.get::<MaterialBank>()?;
    let selection = view.selection();
    let key = selection.file.and_then(|file| Some(bank.find(file)?.2.key.to_string()));
    let mut sources: Vec<_> = bank.binders().iter().map(|binder| binder.source).collect();
    sources.dedup();
    Ok(ViewState {
        view: args.view,
        source: view.source(),
        sources,
        binder: selection.binder,
        binder_name: selection.binder.and_then(|doc| Some(bank.binder(doc)?.name.clone())),
        file: selection.file,
        short_name: key.as_deref().map(|key| short_name(key).to_owned()),
        key,
        parameter_search: view.search(PropertySection::Parameters).clone(),
        texture_search: view.search(PropertySection::Textures).clone(),
        container_search: view.list_search(SearchedList::Containers).clone(),
        file_search: view.list_search(SearchedList::Files).clone(),
        kinds: view.kinds().names(),
        all_kinds: MaterialKinds::ALL.map(|(_, name)| name.to_owned()).to_vec(),
        version: project.version(),
        docs: selection.binder.into_iter().collect(),
    })
}

fn select_binder(project: &mut Project, args: SelectBinder) -> Result<()> {
    let binder = project.parts.get::<MaterialBank>()?.binder(args.binder);
    let (source, doc) = binder.map(|binder| (binder.source, binder.doc)).ok_or_else(gone)?;
    MaterialViews::update(project, args.view, |view| view.select_binder(source, doc))
}

fn select_file(project: &mut Project, args: InView) -> Result<()> {
    let (binder, ..) = project.parts.get::<MaterialBank>()?.material(args.file)?;
    let (source, doc) = (binder.source, binder.doc);
    MaterialViews::update(project, args.view, |view| view.select_file(source, doc, args.file))
}
