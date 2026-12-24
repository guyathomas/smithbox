use sb_contract::{DocId, Project, Registry, Result, VanillaStatus};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_texture::{format_label, get_info, is_editable};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{
    copying, vanilla, Container, ContainerFile, ContainerKind, Content, TextureBank, TpfContent, VanillaTextures,
};
use crate::edit::split_name;

pub fn register(r: &mut Registry) {
    r.task("texture/container/open", |cx, args: OfContainer| super::open(&cx, &VfsPath::new(&args.path)?));
    r.query("texture/container/state", state);
    r.query("texture/container/statuses", statuses);
    r.task("texture/container/compare", |cx, args: OfContainer| vanilla::compare(&cx, &VfsPath::new(&args.path)?));
    r.task("texture/container/copy-to-project", |cx, args: OfContainer| {
        copying::copy_to_project(&cx, &VfsPath::new(&args.path)?)
    });
    r.query("texture/container/copy-as-problem", |project, args: CopyAs| {
        copying::copy_as_problem(project, &VfsPath::new(&args.path)?, &args.name)
    });
    r.task("texture/container/copy-as", |cx, args: CopyAs| {
        copying::copy_as(&cx, &VfsPath::new(&args.path)?, &args.name).map(|path| path.as_str().to_owned())
    });
    r.query("texture/tpf/textures", textures);
}

/// A container by its path, as the lists of files have it.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "TextureContainerPath")]
pub struct OfContainer {
    pub path: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "CopyContainerAs")]
pub struct CopyAs {
    pub path: String,
    /// Without folder and extension.
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "TextureContainerKind")]
pub enum KindInfo {
    /// A TPF by itself, which can't get others beside it.
    Loose,
    Binder,
    /// A `.tpfbhd` with its `.tpfbdt`.
    Packed,
}

/// The state of an open container. It changes with its document.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "TextureContainerState")]
pub struct ContainerState {
    pub doc: DocId,
    pub path: String,
    pub name: String,
    pub kind: KindInfo,
    /// The project has it, and the game loads that one.
    pub is_own: bool,
    pub unsaved: bool,
    /// Only the files that are TPFs or should be.
    pub tpfs: Vec<TpfInfo>,
    pub version: u32,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TpfInfo {
    pub id: u32,
    /// As in the binder, often a whole path.
    pub name: String,
    /// The name without folder and extensions, which is what a rename changes.
    pub stem: String,
    pub textures: usize,
    pub modified: bool,
    /// It couldn't be read. It is kept as it is.
    pub unreadable: bool,
    /// Only those of PC games are.
    pub editable: bool,
    /// Such as `PC` or `PS4`.
    pub platform: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfTpf {
    pub tpf: u32,
}

/// The textures of a TPF. They change with the document of the container.
#[derive(Debug, Clone, Serialize, TS)]
pub struct TpfTextures {
    pub doc: DocId,
    pub textures: Vec<TextureEntry>,
    pub version: u32,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TextureEntry {
    pub id: u32,
    pub name: String,
    pub width: i32,
    pub height: i32,
    /// Null when the texture can't be read, and for those of consoles, whose properties have it.
    pub format: Option<String>,
}

/// How the TPFs and textures of an open container compare with the game's.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "TextureStatuses")]
pub struct Statuses {
    pub container: VanillaStatus,
    /// `texture/container/compare` has to run first, and until then everything has the status `None`.
    pub missing: bool,
    pub tpfs: Vec<StatusOf>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "TpfStatus")]
pub struct StatusOf {
    pub id: u32,
    pub status: VanillaStatus,
    /// In the order of the textures.
    pub textures: Vec<VanillaStatus>,
}

/// The files that a list shows.
fn shown(container: &Container) -> impl Iterator<Item = &ContainerFile> {
    container.files().iter().filter(|file| !matches!(file.content(), Content::Other))
}

/// Null when it isn't open.
fn state(project: &Project, args: OfContainer) -> Result<Option<ContainerState>> {
    let bank = project.parts.get::<TextureBank>()?;
    let path = VfsPath::new(&args.path)?;
    let Some(container) = bank.find(&path) else { return Ok(None) };
    let info = |file: &ContainerFile| {
        let tpf = file.tpf().map(|content| &*content.tpf);
        TpfInfo {
            id: file.id,
            name: file.name.to_string(),
            stem: split_name(&file.name).1.to_owned(),
            textures: tpf.map_or(0, |tpf| tpf.textures.len()),
            modified: file.is_modified(),
            unreadable: tpf.is_none(),
            editable: is_editable(tpf),
            platform: tpf.map(|tpf| crate::edit::platform_name(tpf.platform)),
        }
    };
    Ok(Some(ContainerState {
        doc: container.doc,
        path: container.entry.path.as_str().to_owned(),
        name: container.entry.name.clone(),
        kind: match container.kind {
            ContainerKind::Loose => KindInfo::Loose,
            ContainerKind::Binder => KindInfo::Binder,
            ContainerKind::Packed => KindInfo::Packed,
        },
        is_own: bank.is_project_file(&path),
        unsaved: project.documents().is_unsaved(container.doc),
        tpfs: shown(container).map(info).collect(),
        version: project.version(),
    }))
}

fn textures(project: &Project, args: OfTpf) -> Result<TpfTextures> {
    let (container, _, content) = project.parts.get::<TextureBank>()?.tpf(args.tpf)?;
    let entry = |(id, texture): (u32, &sb_assets::tpf::Texture)| {
        let (width, height, format) = match &texture.header {
            // To read one of a console all of it is rearranged, and the list only needs its size
            Some(header) => (header.width.into(), header.height.into(), None),
            None => {
                let info = get_info(&content.tpf, texture);
                (info.width, info.height, info.readable.then(|| format_label(info.format)))
            }
        };
        TextureEntry { id, name: texture.name.clone(), width, height, format }
    };
    Ok(TpfTextures {
        doc: container.doc,
        textures: content.textures().map(entry).collect(),
        version: project.version(),
    })
}

fn statuses(project: &Project, args: OfContainer) -> Result<Option<Statuses>> {
    let path = VfsPath::new(&args.path)?;
    let Some(container) = project.parts.get::<TextureBank>()?.find(&path) else { return Ok(None) };
    let files = &project.parts.get::<ProjectModel>()?.files;
    let vanilla = project.parts.get::<VanillaTextures>()?;
    let status = |file: &ContainerFile, texture: Option<&str>| vanilla.status(files, container, file, texture);
    let textures = |file: &ContainerFile, content: &TpfContent| {
        content.tpf.textures.iter().map(|texture| status(file, Some(&texture.name))).collect()
    };
    let of = |file: &ContainerFile| StatusOf {
        id: file.id,
        status: status(file, None),
        textures: file.tpf().map(|content| textures(file, content)).unwrap_or_default(),
    };
    Ok(Some(Statuses {
        container: VanillaTextures::container_status(files, &path),
        missing: vanilla.is_missing(files, &path),
        tpfs: shown(container).map(of).collect(),
    }))
}
