use sb_contract::{Changes, DocId, Project, Registry, Result};
use sb_edit::Edit;
use sb_project::vfs::VfsPath;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{
    add_empty_tpf, copy_texture, delete_texture, delete_tpf, duplicate_texture, duplicate_tpf, history, paste_textures,
    read, rename_tpf, tpf_problem, EditTextures, TextureViews,
};
use crate::bank::TextureBank;

pub fn register(r: &mut Registry) {
    r.query("texture/views", views);
    r.query("texture/view/state", state);
    r.edit("texture/view/open", |project, (): ()| TextureViews::open(project));
    r.edit("texture/view/close", |project, args: OfView| TextureViews::close(project, args.view));
    r.edit("texture/view/activate", |project, args: OfView| TextureViews::activate(project, args.view));
    r.edit("texture/view/select-container", |project, args: SelectContainer| {
        TextureViews::select_container(project, args.view, VfsPath::new(&args.path)?)
    });
    r.edit("texture/view/select-tpf", |project, args: TpfInView| {
        TextureViews::select_tpf(project, args.view, args.tpf)
    });
    r.edit("texture/view/select-texture", |project, args: TextureInView| {
        TextureViews::select_texture(project, args.view, args.texture)
    });
    r.task("texture/view/read", |cx, args: OfView| read(&cx, args.view));

    r.edit("texture/tpf/add-empty", |project, args: AddTpf| {
        run(project, args.view, |project| add_empty_tpf(project, args.view, args.doc, args.like).map(Some))
    });
    r.edit("texture/tpf/duplicate", |project, args: TpfInView| {
        run(project, args.view, |project| duplicate_tpf(project, args.view, args.tpf).map(Some))
    });
    r.edit("texture/tpf/delete", |project, args: TpfInView| {
        run(project, args.view, |project| delete_tpf(project, args.view, args.tpf).map(Some))
    });
    r.query("texture/tpf/name-problem", |project, args: TpfName| tpf_problem(project, args.tpf, &args.name));
    r.edit("texture/tpf/rename", |project, args: RenameTpf| {
        run(project, args.view, |project| rename_tpf(project, args.view, args.tpf, &args.name))
    });

    r.edit("texture/entry/duplicate", |project, args: TextureInView| {
        run(project, args.view, |project| duplicate_texture(project, args.view, args.texture).map(Some))
    });
    r.edit("texture/entry/delete", |project, args: TextureInView| {
        run(project, args.view, |project| delete_texture(project, args.view, args.texture).map(Some))
    });
    r.edit("texture/entry/copy", |project, args: OfTexture| copy_texture(project, args.texture));
    r.edit("texture/entry/paste", |project, args: PasteTextures| {
        run(project, args.view, |project| paste_textures(project, args.view, args.tpf, args.after))
    });
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfTextureView")]
pub struct OfView {
    pub view: u32,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SelectContainer {
    pub view: u32,
    /// Of the container in the lists of files.
    pub path: String,
}

/// A TPF, and the view that shows it or whose history gets the edit.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct TpfInView {
    pub view: u32,
    pub tpf: u32,
}

/// A texture, and the view that shows it or whose history gets the edit.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct TextureInView {
    pub view: u32,
    pub texture: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfTexture {
    pub texture: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct AddTpf {
    pub view: u32,
    /// The container.
    pub doc: DocId,
    /// The new one is made like this and comes after it. Null takes the first TPF.
    pub like: Option<u32>,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct TpfName {
    pub tpf: u32,
    /// Without folder and extensions.
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct RenameTpf {
    pub view: u32,
    pub tpf: u32,
    /// Without folder and extensions, which stay.
    pub name: String,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct PasteTextures {
    pub view: u32,
    pub tpf: u32,
    /// The texture that the copies come after. Null puts them at the end.
    pub after: Option<u32>,
}

/// An open view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "TextureViewInfo")]
pub struct ViewInfo {
    pub view: u32,
    /// The one that links use.
    pub active: bool,
    /// The name of the selected texture.
    pub shown: Option<String>,
}

/// What a view shows. It changes with every `view-changed` of the view, and with its document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "TextureViewState")]
pub struct ViewState {
    pub view: u32,
    /// The path of the container.
    pub container: Option<String>,
    /// Null when the container isn't open: `texture/view/read` opens it.
    pub doc: Option<DocId>,
    pub tpf: Option<u32>,
    pub texture: Option<u32>,
    /// How many textures "Paste" adds.
    pub copied: usize,
    pub version: u32,
}

/// Does an edit in the history of a view. Null when there was nothing to do.
fn run(
    project: &mut Project,
    view: u32,
    action: impl FnOnce(&Project) -> Result<Option<EditTextures>>,
) -> Result<Option<Changes>> {
    project.parts.get::<TextureViews>()?.get(view)?;
    // Before the action is made, or it takes a value that is only shown for the old one
    project.take_back()?;
    let action = action(project)?;
    action.map(|action| project.execute(history(view), Box::new(action))).transpose()
}

fn views(project: &Project, (): ()) -> Result<Vec<ViewInfo>> {
    let (views, bank) = (project.parts.get::<TextureViews>()?, project.parts.get::<TextureBank>()?);
    let info = |(number, view): (u32, &super::TextureView)| ViewInfo {
        view: number,
        active: number == views.active(),
        shown: view.texture().and_then(|texture| Some(bank.texture(texture).ok()?.texture.name.clone())),
    };
    Ok(views.open_views().map(info).collect())
}

fn state(project: &Project, args: OfView) -> Result<ViewState> {
    let view = project.parts.get::<TextureViews>()?.get(args.view)?;
    let bank = project.parts.get::<TextureBank>()?;
    Ok(ViewState {
        view: args.view,
        container: view.container().map(|path| path.as_str().to_owned()),
        doc: view.container().and_then(|path| bank.find(path)).map(|container| container.doc),
        tpf: view.tpf(),
        texture: view.texture(),
        copied: bank.clipboard().len(),
        version: project.version(),
    })
}
