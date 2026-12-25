//! The TPFs that the images of movies and the icons of params are taken from.

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_assets::Tpf;
use sb_contract::{Part, Project, Result};
use sb_project::vfs::VfsPath;

use crate::bank::{Container, Reader, TextureBank};

/// How many bytes of TPFs that aren't open in the editor stay in memory.
const KEPT: usize = 512 << 20;

/// The files that aren't open in the editor, as they were when they were read first. Every project has it, with the editor or
/// without.
#[derive(Debug, Default)]
pub struct SheetFiles {
    /// How often they were forgotten.
    reloads: u32,
    files: Arc<Mutex<Files>>,
}

impl Part for SheetFiles {}

#[derive(Debug, Default)]
struct Files {
    /// The one used last is at the end.
    tpfs: Vec<(VfsPath, Arc<Tpf>)>,
    /// The textures of each that was read, also when that isn't kept. A file that can't be read has none.
    textures: HashMap<VfsPath, Arc<Vec<String>>>,
}

impl SheetFiles {
    /// Reads them all again when they are needed next.
    pub fn forget(&mut self) {
        *self = Self { reloads: self.reloads + 1, ..Self::default() };
    }

    pub fn reloads(&self) -> u32 {
        self.reloads
    }
}

/// Reads them, and takes those that are open in the editor from there, with what isn't saved yet.
pub(crate) struct SheetReader {
    pub reader: Reader,
    open: HashMap<VfsPath, Arc<Tpf>>,
    files: Arc<Mutex<Files>>,
    /// The key of the message for one that can't be read.
    failed: &'static str,
}

impl SheetReader {
    pub fn new(project: &Project, failed: &'static str) -> Result<Self> {
        let open = project.parts.get::<TextureBank>().map_or(&[][..], TextureBank::containers);
        let first =
            |container: &Container| Some((container.entry.path.clone(), container.tpfs().next()?.1.tpf.clone()));
        Ok(Self {
            reader: Reader::new(project)?,
            open: open.iter().filter(|open| open.entry.path.key().starts_with("/menu")).filter_map(first).collect(),
            files: project.parts.get::<SheetFiles>()?.files.clone(),
            failed,
        })
    }

    /// The names of the textures of a TPF.
    pub fn textures(&self, path: &VfsPath) -> Arc<Vec<String>> {
        if let Some(tpf) = self.open.get(path) {
            return Arc::new(names(tpf));
        }
        if let Some(textures) = self.files.lock().textures.get(path) {
            return textures.clone();
        }
        self.tpf(path);
        self.files.lock().textures.get(path).cloned().unwrap_or_default()
    }

    /// `None` for one that can't be read, which is in the log.
    pub fn tpf(&self, path: &VfsPath) -> Option<Arc<Tpf>> {
        if let Some(tpf) = self.open.get(path) {
            return Some(tpf.clone());
        }
        let find = |files: &mut Files| {
            let found = files.tpfs.remove(files.tpfs.iter().position(|(other, _)| other == path)?);
            files.tpfs.push(found.clone());
            Some(found.1)
        };
        {
            let mut files = self.files.lock();
            if let Some(tpf) = find(&mut files) {
                return Some(tpf);
            }
            if files.textures.get(path).is_some_and(|textures| textures.is_empty()) {
                return None;
            }
        }
        let read = || self.reader.tpf(path.file_name(), &self.reader.data(self.reader.files.fs(), path)?);
        let tpf = read().map(Arc::new);
        let mut files = self.files.lock();
        if let Some(tpf) = find(&mut files) {
            return Some(tpf);
        }
        let tpf = match tpf {
            Ok(tpf) => tpf,
            Err(error) => {
                tracing::error!("{} {error}", self.reader.words.format(self.failed, &[&path.as_str()]));
                files.textures.insert(path.clone(), Arc::default());
                return None;
            }
        };
        files.textures.insert(path.clone(), Arc::new(names(&tpf)));
        files.tpfs.push((path.clone(), tpf.clone()));
        let size = |tpf: &Tpf| tpf.textures.iter().map(|texture| texture.bytes.len()).sum::<usize>();
        let mut kept: usize = files.tpfs.iter().map(|(_, tpf)| size(tpf)).sum();
        while kept > KEPT && files.tpfs.len() > 1 {
            kept -= size(&files.tpfs.remove(0).1);
        }
        Some(tpf)
    }
}

fn names(tpf: &Tpf) -> Vec<String> {
    tpf.textures.iter().map(|texture| texture.name.clone()).collect()
}
