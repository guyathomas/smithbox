//! The file half of WallBank and EdgeBank. Read only the members a bank understands.
//! On save read the binder again so that members outside this edit stay intact.

use super::{Archive, Bank, Content};
use crate::{
    companion::{
        store::{Created, Slot},
        writing::Original,
        Fingerprint, SavedBytes, Writing,
    },
    session::{FileKind, MapBank, MapSource, OpenMap, Publish},
};
use sb_containers::{
    binder::{FileFlags, Format},
    BinderFile, Bxf4, Bxf4Reader, DcxType, ReadOptions,
};
use sb_contract::{AppError, DocId, Project, ProjectType, Result, TaskContext};
use sb_edit::{PendingFile, SaveFiles};
use sb_io::SoulsFile;
use sb_mapfiles::{Edge, NoJumpWall, Wall};
use sb_maps::read::read_options;
use sb_project::vfs::VfsPath;
use std::sync::Arc;

pub(super) fn paths(kind: FileKind, map: &str) -> Result<[VfsPath; 2]> {
    let stem = if kind == FileKind::Edge { "edge" } else { "wall" };
    let base = format!("/map/{map}/{map}.{stem}");
    Ok([VfsPath::new(&format!("{base}bhd"))?, VfsPath::new(&format!("{base}bdt"))?])
}

fn filename(name: &str) -> &str {
    name.rsplit(['\\', '/']).next().unwrap_or_default()
}

impl Content {
    fn read(name: &str, bytes: Arc<[u8]>, options: &ReadOptions) -> Result<(Self, Original)> {
        if name.ends_with(".edge.dcx") {
            let (file, original) = Original::read::<Edge>(bytes, options)?;
            Ok((Self::Edge(Arc::new(file)), original))
        } else if name.ends_with(".wall.dcx") {
            let (file, original) = Original::read::<Wall>(bytes, options)?;
            Ok((Self::Wall(Arc::new(file)), original))
        } else {
            let (file, original) = Original::read::<NoJumpWall>(bytes, options)?;
            Ok((Self::NoJump(Arc::new(file)), original))
        }
    }

    fn bytes(&self) -> Result<Vec<u8>> {
        Ok(match self {
            Self::Edge(v) => v.to_bytes()?,
            Self::Wall(v) => v.to_bytes()?,
            Self::NoJump(v) => v.to_bytes()?,
        })
    }
}

impl MapBank for Bank {
    fn kind(&self) -> FileKind {
        self.0
    }
    fn read(&self, cx: &TaskContext, source: &MapSource) -> Result<Option<Publish>> {
        let game = source.model.descriptor.project_type;
        if game != ProjectType::SDT {
            return Ok(None);
        }
        let kind = self.0;
        let [header, data] = paths(kind, &source.map.name)?;
        let fs = source.model.files.fs();
        let Some(head) = fs.try_read(&header)? else {
            if fs.exists(&data) {
                return Err(AppError::conflict(format!("Missing binder header {header}")));
            }
            return Ok(Some(Box::new(move |project, map| {
                super::super::store::scanned(project, map, kind, Default::default())
            })));
        };
        let options = read_options(game, &source.settings);
        let binder = Bxf4Reader::new(&head, fs.read(&data)?.to_vec(), &options)?;
        let mut archive = Archive { loaded: true, ..Default::default() };
        for member in &binder.files {
            cx.check()?;
            let Some(path) = &member.name else { continue };
            let name = filename(path).to_ascii_lowercase();
            if kind == FileKind::Edge {
                if !name.ends_with(".edge.dcx") {
                    continue;
                }
                archive.prefix = path[..path.len() - name.len()].to_string();
            } else if !name.ends_with(".wall.dcx") && !name.ends_with(".nojumpwall.dcx") {
                continue;
            }
            let read = || Content::read(&name, binder.read_file(member)?.as_ref().into(), &options);
            match read() {
                Ok((value, original)) if !archive.files.contains_key(&name) => {
                    archive.originals.insert(name.clone(), Arc::new(original));
                    archive.files.insert(name, value);
                }
                Ok(_) => {
                    archive.damaged.insert(name);
                }
                Err(error) => {
                    tracing::error!("Reading {name} in {header} failed: {error}");
                    archive.damaged.insert(name);
                }
            }
        }
        Ok(Some(Box::new(move |project, map| Slot::open(project, map, kind, header, archive).map(drop))))
    }
    fn unload(&self, project: &mut Project, map: DocId) {
        Slot::<Archive>::unload(project, map, self.0);
    }
    fn save(&self, project: &Project, map: &OpenMap, due: &[DocId]) -> Result<Vec<PendingFile>> {
        let mut jobs = Vec::new();
        let kind = self.0;
        for file in map.files().iter().filter(|file| due.contains(&file.doc)) {
            let Some(slot) = Slot::<Archive>::get(project, file.doc) else { continue };
            let writing = Writing::new(project)?;
            let paths = paths(kind, map.name())?;
            jobs.push(slot.pending(file.doc, paths.to_vec(), move |files, saved, next, created| {
                next.write(files, &paths, kind, &writing, &saved, created)
            }));
        }
        Ok(jobs)
    }
}

impl Archive {
    /// Read the latest binder to keep other entries, but require the precise
    /// member that this undo state is about to change or remove.
    fn check_member(&self, binder: &Bxf4, name: &str, writing: &Writing) -> Result<SavedBytes> {
        let disk = match self.originals.get(name) {
            Some(original) => original.saved.clone(),
            None => self.additions.lock().entry(name.to_owned()).or_default().clone(),
        };
        let mut entries = binder
            .files
            .iter()
            .filter(|file| file.name.as_deref().is_some_and(|s| filename(s).eq_ignore_ascii_case(name)));
        let current = entries.next();
        if entries.next().is_some() {
            return Err(Fingerprint::changed(&writing.text, name));
        }
        disk.lock().check(current.map(|file| file.bytes.as_slice()), &writing.text, name)?;
        Ok(disk)
    }

    fn write(
        &self,
        files: &SaveFiles,
        paths: &[VfsPath; 2],
        kind: FileKind,
        writing: &Writing,
        saved: &Archive,
        created: &mut Created,
    ) -> Result<()> {
        let [header, data] = paths;
        if saved.files == self.files {
            return Ok(());
        }
        // A new pair must still be absent when published. An existing pair
        // must still be the exact binder whose other members we preserved.
        let review = files.files().review_write(paths)?;
        if !self.loaded {
            created.check(files, header, true)?;
            created.check(files, data, true)?;
        }
        let fs = files.files().fs();
        let mut binder = match (fs.try_read(header)?, fs.try_read(data)?) {
            (Some(h), Some(d)) => Bxf4::read_with(&h, &d, &writing.options)?,
            (None, None) if !self.loaded && !created.contains(header) => Bxf4 {
                version: "07D7R6".into(),
                format: Format::IDS | Format::NAMES1 | Format::NAMES2 | Format::COMPRESSION,
                unicode: kind == FileKind::Edge,
                extended: 4,
                ..Default::default()
            },
            _ => return Err(AppError::conflict(format!("Incomplete binder {header}"))),
        };
        let mut published = Vec::new();
        for name in saved.files.keys().filter(|name| !self.files.contains_key(*name)) {
            if self.loaded {
                published.push((self.check_member(&binder, name, writing)?, Fingerprint::default()));
            }
            binder.files.retain(|f| !f.name.as_deref().is_some_and(|s| filename(s).eq_ignore_ascii_case(name)));
        }
        for (name, value) in &self.files {
            if saved.files.get(name) == Some(value) {
                continue;
            }
            let bytes = value.bytes()?;
            let packed = if let Some(original) = self.originals.get(name) {
                original.pack(writing, bytes)?
            } else {
                writing.pack(bytes, DcxType::DcxKrak)?
            };
            if self.loaded {
                published.push((self.check_member(&binder, name, writing)?, Fingerprint::of(&packed)));
            }
            if let Some(file) = binder
                .files
                .iter_mut()
                .find(|f| f.name.as_deref().is_some_and(|s| filename(s).eq_ignore_ascii_case(name)))
            {
                file.bytes = packed;
            } else {
                let id = binder
                    .files
                    .iter()
                    .map(|f| f.id)
                    .max()
                    .unwrap_or(-1)
                    .checked_add(1)
                    .ok_or_else(|| AppError::invalid("Binder file ID overflow"))?;
                binder.files.push(BinderFile::new(
                    FileFlags::FLAG1,
                    id,
                    Some(format!("{}{name}", self.prefix)),
                    packed,
                ));
            }
        }
        let (head, bytes) = binder.write()?;
        files.write_reviewed(review, &[(header, &head), (data, &bytes)])?;
        for (disk, fingerprint) in published {
            *disk.lock() = fingerprint;
        }
        if !self.loaded {
            created.remember(header, head);
            created.remember(data, bytes);
        }
        Ok(())
    }
}
