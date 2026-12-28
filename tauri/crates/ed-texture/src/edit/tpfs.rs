//! The edits of the TPFs of a container (`TpfCommands.cs`).

use std::collections::HashMap;

use sb_assets::tpf::TpfLayout;
use sb_assets::Tpf;
use sb_containers::DcxType;
use sb_contract::{AppError, DocId, Project, Result};
use sb_io::SoulsFile;
use sb_settings::Localization;

use super::action::check_editable;
use super::names::{split_name, tpf_name_problem, unique_stem};
use super::{EditTextures, TextureChange};
use crate::bank::{gone, Container, ContainerFile, ContainerKind, CopiedTpf, TextureBank, TpfContent};

/// An error unless TPFs can be added, removed and renamed in the container: in a binder of a PC game, but not in a loose TPF,
/// which is no container.
fn check_container(project: &Project, container: &Container) -> Result<()> {
    if container.kind == ContainerKind::Loose {
        return Err(AppError::refused("A TPF outside of a binder can't get others beside it, or another name"));
    }
    container.tpfs().try_for_each(|(_, content)| check_editable(project, &content.tpf))
}

/// A file made like another one: with its folder, extensions, flags and compression, and the next number.
fn new_file(
    project: &Project,
    container: &Container,
    like: Option<&ContainerFile>,
    stem: &str,
    tpf: TpfContent,
) -> Result<ContainerFile> {
    let (folder, _, extensions) = like.map_or(("", "", ".tpf"), |like| split_name(&like.name));
    let last = container.files().iter().map(|file| file.number).max();
    let number = match last.filter(|last| *last >= 0) {
        Some(last) => last.checked_add(1).ok_or_else(|| AppError::invalid("Texture binder ID overflow"))?,
        None => -1,
    };
    Ok(ContainerFile::new(project.new_id(), format!("{folder}{stem}{extensions}"), number, like, tpf))
}

fn index_in(container: &Container, file: u32) -> Result<usize> {
    container.files().iter().position(|other| other.id == file).ok_or_else(gone)
}

/// The packing rules of the game, without the bytes that only that file has.
fn layout_like(layout: &TpfLayout) -> TpfLayout {
    TpfLayout {
        first_align: if layout.first_gap.is_none() { layout.first_align } else { 1 },
        first_gap: None,
        first_pad_bytes: None,
        data_align: layout.data_align,
        trail_align: if layout.trailing.is_none() { layout.trail_align } else { 1 },
        trailing: None,
        trail_pad_bytes: None,
        size_rule: layout.size_rule,
    }
}

/// Adds an empty TPF made like another one, after it, or like the first one of the container.
pub fn add_empty_tpf(project: &Project, view: u32, container: DocId, like: Option<u32>) -> Result<EditTextures> {
    let container = project.parts.get::<TextureBank>()?.container(container)?;
    check_container(project, container)?;
    let like = match like {
        Some(like) => Some(container.tpfs().find(|(file, _)| file.id == like).ok_or_else(gone)?),
        None => container.tpfs().next(),
    };
    let tpf = like.map_or_else(Tpf::default, |(_, like)| Tpf {
        textures: Vec::new(),
        platform: like.tpf.platform,
        encoding: like.tpf.encoding,
        flag2: like.tpf.flag2,
        layout: like.tpf.layout.as_ref().map(layout_like),
    });
    let content = TpfContent::new(tpf, Vec::new(), like.map_or(DcxType::None, |(_, like)| like.compression));
    let stem = like.map_or("new".to_owned(), |(file, _)| format!("{}_new", split_name(&file.name).1));
    let file = new_file(project, container, like.map(|(file, _)| file), &unique_stem(container, &stem), content)?;
    let index = like.map_or(Ok(container.files().len()), |(file, _)| index_in(container, file.id).map(|at| at + 1))?;
    let words = project.shared.get::<Localization>();
    let change = TextureChange::InsertTpf { container: container.doc, index, file };
    Ok(EditTextures::new(view, words.get("TEXVIEW_InternalFileList_Context_Add_TPF"), vec![change]))
}

/// Adds TPFs of other containers at the end, each into the one it comes with. They keep the spelling of their names, and get
/// the folder and extensions of those that are there (`MapTextureTransferApply.Add`). Also for the games of consoles, as nothing
/// in the TPFs is changed.
pub fn add_copied_tpfs(
    project: &Project,
    view: u32,
    name: &str,
    copies: Vec<(DocId, CopiedTpf)>,
) -> Result<EditTextures> {
    let bank = project.parts.get::<TextureBank>()?;
    let mut added: HashMap<DocId, usize> = HashMap::new();
    let mut changes = Vec::with_capacity(copies.len());
    for (doc, copy) in copies {
        let container = bank.container(doc)?;
        if container.kind == ContainerKind::Loose {
            return Err(AppError::refused("A TPF outside of a binder can't get others beside it"));
        }
        let before = added.entry(doc).or_default();
        let like = container.tpfs().next().map(|(file, _)| file);
        let (_, stem, own_extensions) = split_name(&copy.name);
        let (folder, _, extensions) = like.map_or(("", "", own_extensions), |like| split_name(&like.name));
        let last = container.files().iter().map(|file| file.number).max().unwrap_or(-1);
        let number = i32::try_from(*before)
            .ok()
            .and_then(|offset| last.checked_add(offset))
            .and_then(|number| number.checked_add(1))
            .ok_or_else(|| AppError::invalid("Texture binder ID overflow"))?;
        let ids = project.ids(copy.tpf.textures.len() as u32).collect();
        let content = TpfContent::new(copy.tpf, ids, copy.compression);
        let mut file =
            ContainerFile::new(project.new_id(), format!("{folder}{stem}{extensions}"), number, like, content);
        file.compression = copy.binder_compression;
        let index = container.files().len() + *before;
        *before += 1;
        changes.push(TextureChange::InsertTpf { container: doc, index, file });
    }
    Ok(EditTextures::new(view, name, changes))
}

/// Adds a copy of a TPF with all its textures after it.
pub fn duplicate_tpf(project: &Project, view: u32, tpf: u32) -> Result<EditTextures> {
    let (container, file, content) = project.parts.get::<TextureBank>()?.tpf(tpf)?;
    check_container(project, container)?;
    // Written and read back, for textures that aren't where those of the first one were
    let copy = Tpf::from_bytes(&content.tpf.to_bytes()?)?;
    let ids = project.ids(copy.textures.len() as u32).collect();
    let content = TpfContent::new(copy, ids, content.compression);
    let stem = split_name(&file.name).1;
    let copy = new_file(project, container, Some(file), &unique_stem(container, &format!("{stem}_copy")), content)?;
    let index = index_in(container, tpf)? + 1;
    let change = TextureChange::InsertTpf { container: container.doc, index, file: copy };
    Ok(EditTextures::new(view, step(project, "TEXVIEW_InternalFileList_Context_Duplicate_TPF", stem), vec![change]))
}

pub fn delete_tpf(project: &Project, view: u32, tpf: u32) -> Result<EditTextures> {
    let (container, file, _) = project.parts.get::<TextureBank>()?.tpf(tpf)?;
    check_container(project, container)?;
    let step = step(project, "TEXVIEW_InternalFileList_Context_Delete_TPF", split_name(&file.name).1);
    Ok(EditTextures::new(view, step, vec![TextureChange::RemoveTpf(tpf)]))
}

/// Why a TPF can't have a name, for the user. Its own name is no problem.
pub fn tpf_problem(project: &Project, tpf: u32, name: &str) -> Result<Option<String>> {
    let (container, file, _) = project.parts.get::<TextureBank>()?.tpf(tpf)?;
    let words = project.shared.get::<Localization>();
    let is_own = split_name(&file.name).1 == name;
    Ok(if is_own { None } else { tpf_name_problem(&words, container, name, Some(tpf)) })
}

/// Gives a TPF another name. Its folder and extensions stay. `None` when it is the name it has.
pub fn rename_tpf(project: &Project, view: u32, tpf: u32, name: &str) -> Result<Option<EditTextures>> {
    let (container, file, _) = project.parts.get::<TextureBank>()?.tpf(tpf)?;
    check_container(project, container)?;
    if let Some(problem) = tpf_problem(project, tpf, name)? {
        return Err(AppError::refused(problem));
    }
    let (folder, stem, extensions) = split_name(&file.name);
    if stem == name {
        return Ok(None);
    }
    let change = TextureChange::RenameTpf(tpf, format!("{folder}{name}{extensions}").into());
    let step = step(project, "TEXVIEW_InternalFileList_Context_Rename_TPF", &format!("{stem} → {name}"));
    Ok(Some(EditTextures::new(view, step, vec![change])))
}

fn step(project: &Project, key: &str, name: &str) -> String {
    format!("{}: {name}", project.shared.get::<Localization>().get(key))
}
