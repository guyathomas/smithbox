//! How the saved containers compare with the game's, for the colours of the lists (`TextureVanillaCompare.cs`).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rayon::prelude::*;
use sb_assets::Tpf;
use sb_containers::unwrap_dcx;
use sb_contract::event::ViewChange;
use sb_contract::{AppError, Part, Project, Result, TaskContext, VanillaStatus};
use sb_io::SoulsFile;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{FileSystem, ProjectFiles, VfsPath};

use super::reading::{data_path, is_tpf_name, Opened, Reader};
use super::{containers, Container, ContainerFile, ContainerKind};
use crate::edit::TextureViews;

const LONGEST_WAIT: Duration = Duration::from_secs(30);

/// The containers that were compared with the game's, until they are written again.
#[derive(Debug, Default)]
pub struct VanillaTextures {
    compared: HashMap<VfsPath, Arc<Vec<TpfComparison>>>,
    /// Counts the containers that were written, so that a comparison that was under way is made again.
    writes: u32,
}

impl Part for VanillaTextures {}

/// A TPF of a container that the project changed. What only the game has is in no list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TpfComparison {
    pub name: String,
    pub status: VanillaStatus,
    /// The textures by name. Of several with the same one the first counts.
    pub textures: Vec<(String, VanillaStatus)>,
}

impl VanillaTextures {
    /// How a saved container compares with the game's. `None` until that is known.
    pub fn container_status(files: &ProjectFiles, path: &VfsPath) -> VanillaStatus {
        match (files.status(path), data_path(path)) {
            (VanillaStatus::Unchanged, Some(data)) => match files.status(&data) {
                status @ (VanillaStatus::None | VanillaStatus::Modified) => status,
                _ => VanillaStatus::Unchanged,
            },
            (status, _) => status,
        }
    }

    /// Whether [`compare`] has something to do.
    pub fn is_missing(&self, files: &ProjectFiles, path: &VfsPath) -> bool {
        match Self::container_status(files, path) {
            VanillaStatus::None => true,
            VanillaStatus::Modified => !self.compared.contains_key(path),
            _ => false,
        }
    }

    /// How a TPF compares, and one of its textures if a name is given. This is about what is saved: something new that isn't is
    /// `Added`. `None` until [`compare`] has run for the container.
    pub fn status(
        &self,
        files: &ProjectFiles,
        container: &Container,
        file: &ContainerFile,
        texture: Option<&str>,
    ) -> VanillaStatus {
        let path = &container.entry.path;
        match Self::container_status(files, path) {
            VanillaStatus::Modified => {}
            status => return status,
        }
        let Some(tpfs) = self.compared.get(path) else { return VanillaStatus::None };
        let is_loose = container.kind == ContainerKind::Loose;
        let Some(tpf) = tpfs.iter().find(|tpf| is_loose || tpf.name.eq_ignore_ascii_case(&file.name)) else {
            return VanillaStatus::Added;
        };
        let Some(name) = texture else { return tpf.status };
        let found = tpf.textures.iter().find(|(other, _)| other.eq_ignore_ascii_case(name));
        found.map_or(VanillaStatus::Added, |(_, status)| *status)
    }

    pub(super) fn forget(&mut self, paths: &[VfsPath]) {
        self.writes += 1;
        self.compared.retain(|path, _| !paths.contains(path));
    }
}

/// One TPF as it is stored: its bytes, and the bytes of its textures by name in lower case, if it can be read.
struct Stored {
    name: String,
    data: Vec<u8>,
    textures: Vec<(String, Arc<[u8]>)>,
}

/// Compares the TPFs and textures of a saved container with the game's, if the project changed it. The container needn't be open.
pub fn compare(cx: &TaskContext, path: &VfsPath) -> Result<()> {
    wait_for_status(cx, path)?;
    loop {
        let (reader, writes, is_missing) = cx.read(|project: &Project| {
            if !containers(project)?.any(|entry| entry.path == *path) {
                return Err(AppError::not_found("It isn't one of the texture containers"));
            }
            let files = &project.parts.get::<ProjectModel>()?.files;
            let vanilla = project.parts.get::<VanillaTextures>()?;
            Ok((Reader::new(project)?, vanilla.writes, vanilla.is_missing(files, path)))
        })?;
        if !is_missing {
            return Ok(());
        }
        let own = index(cx, &reader, reader.files.fs(), path)?;
        let game = index(cx, &reader, reader.files.vanilla(), path)?;
        let compared = Arc::new(own.iter().chain(&game).filter_map(|tpf| status_of(tpf, &own, &game)).collect());
        let is_current = cx.edit(|project| {
            let vanilla = project.parts.get_mut::<VanillaTextures>()?;
            let is_current = vanilla.writes == writes;
            if is_current {
                vanilla.compared.insert(path.clone(), compared);
                // The lists can be searched for it
                TextureViews::changed(project, path, ViewChange::Filter);
            }
            Ok(is_current)
        })?;
        if is_current {
            return Ok(());
        }
    }
}

/// The files are compared as a whole on another thread, which says when it is done only by the answer.
fn wait_for_status(cx: &TaskContext, path: &VfsPath) -> Result<()> {
    let files = cx.read(|project| Ok(project.parts.get::<ProjectModel>()?.files.clone()))?;
    let start = Instant::now();
    // There is never an answer for one that can't be read
    while VanillaTextures::container_status(&files, path) == VanillaStatus::None && start.elapsed() < LONGEST_WAIT {
        cx.check()?;
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

/// The first TPF of each name. Those that only the game has are there with the status `None`, as C# has them, because an unsaved
/// one of that name isn't new.
fn status_of(tpf: &Stored, own: &[Stored], game: &[Stored]) -> Option<TpfComparison> {
    let named = |tpfs: &'_ [Stored]| tpfs.iter().position(|other| other.name.eq_ignore_ascii_case(&tpf.name));
    let (saved, vanilla) = (named(own).map(|index| &own[index]), named(game).map(|index| &game[index]));
    let is_first = saved.or(vanilla).is_some_and(|first| std::ptr::eq(first, tpf));
    if !is_first {
        return None;
    }
    let status = |saved: Option<&[u8]>, vanilla: Option<&[u8]>| match (saved, vanilla) {
        (_, None) => VanillaStatus::Added,
        (None, _) => VanillaStatus::None,
        (Some(saved), Some(vanilla)) if saved == vanilla => VanillaStatus::Unchanged,
        _ => VanillaStatus::Modified,
    };
    let textures =
        |tpf: Option<&Stored>| -> Vec<(String, Arc<[u8]>)> { tpf.map(|tpf| tpf.textures.clone()).unwrap_or_default() };
    let (saved_textures, vanilla_textures) = (textures(saved), textures(vanilla));
    let mut known: HashMap<String, VanillaStatus> = HashMap::new();
    let mut compared = Vec::new();
    for (name, _) in saved_textures.iter().chain(&vanilla_textures) {
        let find = |textures: &'_ [(String, Arc<[u8]>)]| {
            textures.iter().find(|(other, _)| other.eq_ignore_ascii_case(name)).map(|(_, data)| data.clone())
        };
        known.entry(name.to_ascii_lowercase()).or_insert_with(|| {
            let status = status(find(&saved_textures).as_deref(), find(&vanilla_textures).as_deref());
            compared.push((name.clone(), status));
            status
        });
    }
    Some(TpfComparison {
        name: tpf.name.clone(),
        status: status(saved.map(|tpf| &*tpf.data), vanilla.map(|tpf| &*tpf.data)),
        textures: compared,
    })
}

fn index(cx: &TaskContext, reader: &Reader, fs: &dyn FileSystem, path: &VfsPath) -> Result<Vec<Stored>> {
    if !fs.exists(path) {
        return Ok(Vec::new());
    }
    let opened = reader.open(fs, path)?;
    let stored = |name: &str, data: Vec<u8>| {
        // One that can't be read is compared by its bytes only
        let plain = unwrap_dcx(&data, &reader.options).ok().map(|(plain, _)| plain);
        let tpf = plain.and_then(|plain| Tpf::from_bytes(&plain).ok());
        let textures = tpf.map(|tpf| tpf.textures).unwrap_or_default();
        let textures = textures.into_iter().map(|texture| (texture.name, texture.bytes)).collect();
        Stored { name: name.to_owned(), data, textures }
    };
    if let Opened::Loose(data, _) = opened {
        return Ok(vec![stored("", data)]);
    }
    let headers: Vec<_> = opened.headers().iter().collect();
    let files = headers.into_par_iter().filter_map(|header| {
        let name = header.name.as_deref().filter(|name| is_tpf_name(name))?;
        let read = || {
            cx.check()?;
            let data = opened.data_of(header, &reader.options)?;
            Ok((!data.is_empty()).then(|| stored(name, data.into_owned())))
        };
        read().transpose()
    });
    files.collect()
}
