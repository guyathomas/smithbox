//! Reuse the area's black albedo or insert a TPF using the Texture Editor's
//! bank and normal paired save. Never fold unrelated unsaved edits into it.
use super::black;
use crate::transfer::{stem, texture_binder, texture_key};
use ed_texture::bank::{self, ContainerFile, StoredTpfs, TextureBank, TpfContent};
use ed_texture::edit::{self, EditTextures, TextureChange, TextureViews};
use sb_assets::tpf::names::packed_files;
use sb_containers::ReadOptions;
use sb_contract::{AppError, DocId, Project, Result, TaskContext};
use sb_edit::{edit_and_save, Edit};
use sb_project::{
    project_model::{FileKind, ProjectModel},
    vfs::VfsPath,
};
use serde::Serialize;
use ts_rs::TS;

#[derive(Serialize, TS)]
pub enum Texture {
    Kept,
    NoBinders,
    NoPattern,
    Existing(String),
    Added { name: String, path: String },
    NotSaved { path: String, reason: String },
}

struct Target {
    doc: DocId,
    version: u32,
    path: VfsPath,
    dirty: bool,
    has_name: bool,
    files: Vec<ContainerFile>,
    sizes: Vec<u64>,
    size: u64,
}

impl Target {
    fn open(cx: &TaskContext, bank: &ProjectModel, options: &ReadOptions, path: &VfsPath, name: &str) -> Result<Self> {
        let doc = bank::open(cx, path)?;
        let headers = packed_files(&bank.files.fs().read(path)?, options)
            .ok_or_else(|| AppError::invalid("Invalid packed texture binder"))?;
        let sizes: Vec<_> = headers
            .iter()
            .map(
                |f| if f.uncompressed_size >= 0 { f.uncompressed_size as u64 } else { f.compressed_size.max(0) as u64 },
            )
            .collect();
        let size = sizes.iter().copied().fold(0u64, u64::saturating_add);
        let matches = |n: &str| edit::split_name(n).1.eq_ignore_ascii_case(name) && bank::is_tpf_name(n);
        let on_disk = headers.iter().any(|f| f.name.as_deref().is_some_and(matches));
        cx.read(|p| {
            let files = p.parts.get::<TextureBank>()?.container(doc)?.files().to_vec();
            let version = p.documents().version(doc).ok_or_else(|| AppError::not_found("Texture binder closed"))?;
            let dirty = p.documents().is_unsaved(doc);
            let has_name = on_disk || files.iter().any(|f| matches(&f.name));
            Ok(Self { doc, version, path: path.clone(), dirty, has_name, files, sizes, size })
        })
    }
}

pub struct Prepared {
    result: Texture,
    change: Option<Insert>,
    reuse: Option<(DocId, u32, VfsPath)>,
}

struct Insert {
    versions: Vec<(DocId, u32)>,
    change: TextureChange,
    doc: DocId,
    path: String,
}

impl From<Texture> for Prepared {
    fn from(result: Texture) -> Self {
        Self { result, change: None, reuse: None }
    }
}

fn tpf_name(path: &str) -> bool {
    let extension = edit::split_name(path).2;
    extension.eq_ignore_ascii_case(".tpf") || extension.eq_ignore_ascii_case(".tpf.dcx")
}

// An open Texture Editor document may be older than the files on disk. Reopen
// the pair together and decode just the member the new FLVER will reference.
fn check_existing(cx: &TaskContext, path: &VfsPath, name: &str) -> Result<()> {
    let stored = StoredTpfs::open(cx, path)?;
    let mut matches =
        stored.files().iter().filter(|f| f.name.as_deref().is_some_and(|n| tpf_name(n) && stem(n) == name));
    let missing = || AppError::conflict(format!("No unambiguous texture {name} in {path}. Reload the texture binder."));
    let file = matches.next().ok_or_else(missing)?;
    if matches.next().is_some()
        || !stored.read(file)?.tpf.textures.iter().any(|t| t.name.eq_ignore_ascii_case(name) && !t.bytes.is_empty())
    {
        return Err(missing());
    }
    Ok(())
}

impl Prepared {
    pub fn albedo(&self) -> Option<&str> {
        match &self.result {
            Texture::Existing(name) | Texture::Added { name, .. } => Some(name),
            _ => None,
        }
    }

    pub fn save(&mut self, cx: &TaskContext, verify: impl FnOnce(&Project) -> Result<()>) -> Result<()> {
        if let (Some((_, _, path)), Texture::Existing(name)) = (&self.reuse, &self.result) {
            let checked = check_existing(cx, path, name);
            cx.check()?;
            if let Err(error) = checked {
                self.result = Texture::NotSaved { path: path.to_string(), reason: error.to_string() };
                self.reuse = None;
            }
        }
        let Some(insert) = self.change.take() else { return Ok(()) };
        let report = edit_and_save(
            cx,
            |p| {
                verify(p)?;
                for (doc, version) in insert.versions {
                    p.check_version(doc, version)?;
                }
                if p.documents().is_unsaved(insert.doc) {
                    return Err(AppError::conflict("The shell texture binder has unsaved edits"));
                }
                let view = p.parts.get::<TextureViews>()?.active();
                let action = EditTextures::new(view, "Add black light-shell texture", vec![insert.change]);
                p.execute(edit::history(view), Box::new(action))?;
                Ok(())
            },
            |p| Ok(vec![bank::pending_file(p, insert.doc)?]),
        )?;
        if let Some(failed) = report.failed.first() {
            self.result = Texture::NotSaved { path: insert.path, reason: failed.error.to_string() };
        }
        Ok(())
    }

    pub fn finish(self, project: &Project) -> Result<Texture> {
        if let Some((doc, version, _)) = self.reuse {
            project.check_version(doc, version)?;
            if project.documents().is_unsaved(doc) {
                return Err(AppError::conflict("The shell texture binder has unsaved edits"));
            }
        }
        Ok(self.result)
    }
}

pub fn prepare(
    cx: &TaskContext,
    bank: &ProjectModel,
    options: &ReadOptions,
    map: &str,
    name: Option<&str>,
) -> Result<Prepared> {
    let Some(name) = name else { return Ok(Texture::Kept.into()) };
    let game = bank.descriptor.project_type;
    let key = texture_key(game, map).ok_or_else(|| AppError::invalid("Invalid texture area"))?;
    if !cx.read(|p| Ok(p.parts.contains::<TextureBank>()))? {
        return Ok(Texture::NoBinders.into());
    }
    let mut targets = Vec::new();
    for entry in bank.locator.list(FileKind::PackedTextures) {
        if texture_binder(game, entry.path.as_str()).as_ref() != Some(&key) {
            continue;
        }
        cx.check()?;
        let target = match Target::open(cx, bank, options, &entry.path, name) {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!("Skipping {} for shell texture: {e}", entry.path);
                continue;
            }
        };
        if target.has_name {
            if target.dirty {
                return Ok(unsaved(&target).into());
            }
            return Ok(Prepared {
                result: Texture::Existing(name.to_owned()),
                change: None,
                reuse: Some((target.doc, target.version, target.path)),
            });
        }
        targets.push(target);
    }
    cx.check()?;
    let Some(target) = targets.iter().min_by_key(|t| t.size) else { return Ok(Texture::NoBinders.into()) };
    if target.dirty {
        return Ok(unsaved(target).into());
    }
    let entries: Vec<_> = targets
        .iter()
        .filter(|t| !t.dirty)
        .flat_map(|t| t.files.iter().zip(&t.sizes))
        .filter(|(file, _)| tpf_name(&file.name))
        .collect();
    let candidates: Vec<_> = entries.iter().map(|(file, size)| (**size, file.tpf().map(|x| x.tpf.as_ref()))).collect();
    let Some(black) = black::make(&candidates, name)? else { return Ok(Texture::NoPattern.into()) };
    let (pattern, _) = entries[black.source];
    let sample = target.files.iter().find(|f| f.tpf().is_some() && tpf_name(&f.name)).unwrap_or(pattern);
    let (folder, _, extension) = edit::split_name(&sample.name);
    let number = target
        .files
        .iter()
        .map(|f| f.number)
        .max()
        .unwrap_or(-1)
        .checked_add(1)
        .ok_or_else(|| AppError::invalid("Texture binder ID overflow"))?;
    let compression = pattern.tpf().ok_or_else(|| AppError::invalid("Unreadable TPF template"))?.compression;
    let change = cx.read(|p| {
        let content = TpfContent::new(black.tpf, vec![p.new_id()], compression);
        let mut file =
            ContainerFile::new(p.new_id(), format!("{folder}{name}{extension}"), number, Some(sample), content);
        file.compression = pattern.compression;
        Ok(TextureChange::InsertTpf { container: target.doc, index: target.files.len(), file })
    })?;
    let versions = targets.iter().map(|t| (t.doc, t.version)).collect();
    let path = target.path.to_string();
    let result = Texture::Added { name: name.to_owned(), path: path.clone() };
    Ok(Prepared { result, change: Some(Insert { versions, change, doc: target.doc, path }), reuse: None })
}
fn unsaved(target: &Target) -> Texture {
    Texture::NotSaved { path: target.path.to_string(), reason: "The binder contains unsaved texture edits".into() }
}
