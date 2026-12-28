use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use super::{bank, closed, file, find, formats::Threads, Bank, Content, File, ListKind, Revision, Saved};
use ed_map::session::{MapSession, ToolFiles};
use sb_containers::{DcxType, ReadOptions};
use sb_contract::{AppError, DocId, Project, ProjectType, Result, SaveReport, TaskContext};
use sb_edit::{DocKey, Edit, PendingFile, Replaced, UnsavedRule};
use sb_mapfiles::aith::Aith;
use sb_project::project_model::{
    compress_for_save, containers_game, read_options, save_compression, FileKind, ProjectModel,
};
use sb_project::vfs::VfsPath;
use sb_settings::Settings;
use serde::Deserialize;
use ts_rs::TS;

pub(super) struct Lists;

impl ToolFiles for Lists {
    fn pending(&self, project: &Project) -> Result<Vec<PendingFile>> {
        let Some(b) = bank(project) else { return Ok(Vec::new()) };
        b.0.keys().copied().filter(|&d| project.documents().is_unsaved(d)).map(|doc| pending(project, doc)).collect()
    }

    fn close(&self, project: &mut Project) -> Result<()> {
        if let Some(b) = bank(project) {
            for doc in b.0.keys().copied().collect::<Vec<_>>() {
                project.close_doc(doc)?;
            }
            project.parts.remove::<Bank>();
        }
        Ok(())
    }
}

fn pending(project: &Project, doc: DocId) -> Result<PendingFile> {
    let f = file(project, doc)?;
    let path = f.path.clone();
    let original = f.saved.as_ref().map(|saved| saved.bytes.clone());
    let text = sb_core::app_host::text(&project.shared);
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let compression = save_compression(game, &project.shared.get::<Settings>(), f.compression);
    let current = f.content.clone();
    let snapshot = current.clone();
    let written = Arc::new(OnceLock::new());
    let saved = written.clone();
    Ok(PendingFile::new(path.file_name().to_owned(), vec![doc], vec![path.clone()], move |files| {
        let review = if let Some(original) = original {
            let review = files.files().review_write(std::slice::from_ref(&path))?;
            if !files.files().writes_redirected()
                && files.files().fs().try_read(&path)?.as_deref() != Some(original.as_ref())
            {
                return Err(AppError::conflict(text("MAPLST_Save_Changed", &[path.relative()])));
            }
            Some(review)
        } else {
            if files.files().fs().exists(&path) {
                return Err(duplicate());
            }
            None
        };
        let bytes: Arc<[u8]> = compress_for_save(current.write()?, compression, &text)?.into();
        if let Some(review) = review {
            files.write_reviewed(review, &[(&path, &bytes)])?;
        } else {
            files.write_new(&path, &bytes)?;
        }
        written.get_or_init(|| bytes);
        Ok(())
    })
    .on_saved(move |project| {
        if let (Some(bytes), Ok(b)) = (saved.get(), project.parts.get_mut::<Bank>()) {
            if let Some(f) = b.0.get_mut(&doc) {
                f.saved = Some(Saved { content: snapshot, bytes: bytes.clone() });
            }
        }
    }))
}

pub(super) fn save(cx: TaskContext, args: Revision) -> Result<SaveReport> {
    sb_edit::save(&cx, |project| {
        project.check_version(args.doc, args.version)?;
        file(project, args.doc)?;
        if !project.documents().is_unsaved(args.doc) {
            return Ok(Vec::new());
        }
        Ok(vec![pending(project, args.doc)?])
    })
}

/// A kind-wide action can only affect the documents that the page showed as dirty.
/// Recheck the whole set before touching the first document.
#[derive(Deserialize, TS)]
pub(super) struct Group {
    kind: ListKind,
    revisions: Vec<Revision>,
}

impl Group {
    fn validate(&self, project: &Project) -> Result<()> {
        let dirty = bank(project)
            .into_iter()
            .flat_map(|b| &b.0)
            .filter(|(doc, f)| f.kind == self.kind && project.documents().is_unsaved(**doc))
            .map(|(&doc, _)| doc)
            .collect::<BTreeSet<_>>();
        let selected = self.revisions.iter().map(|r| r.doc).collect::<BTreeSet<_>>();
        if dirty != selected || selected.len() != self.revisions.len() {
            return Err(AppError::conflict("The set of unsaved lists has changed"));
        }
        for revision in &self.revisions {
            project.check_version(revision.doc, revision.version)?;
        }
        Ok(())
    }
}

pub(super) fn save_kind(cx: TaskContext, args: Group) -> Result<SaveReport> {
    sb_edit::save(&cx, |project| {
        args.validate(project)?;
        args.revisions.iter().map(|revision| pending(project, revision.doc)).collect()
    })
}

fn can_revert(project: &mut Project) -> Result<()> {
    if project.is_saving() {
        return Err(AppError::conflict("Wait for the save to finish before reverting lists"));
    }
    project.take_back()
}

pub(super) fn revert_kind(project: &mut Project, args: Group) -> Result<()> {
    // A stale confirmation must not even take back a live edit in another panel.
    args.validate(project)?;
    can_revert(project)?;
    args.validate(project)?;
    for revision in args.revisions {
        restore(project, revision)?;
    }
    Ok(())
}

pub(super) fn revert(project: &mut Project, args: Revision) -> Result<()> {
    project.check_version(args.doc, args.version)?;
    file(project, args.doc)?;
    can_revert(project)?;
    restore(project, args)
}

fn restore(project: &mut Project, args: Revision) -> Result<()> {
    project.check_version(args.doc, args.version)?;
    let saved = file(project, args.doc)?.saved.as_ref().map(|saved| saved.content.clone());
    if let Some(saved) = saved {
        project.replace(&[args.doc], |project| {
            project.parts.get_mut::<Bank>()?.0.get_mut(&args.doc).ok_or_else(closed)?.content = saved;
            Ok(Replaced::AsSaved)
        })
    } else {
        project.close_doc(args.doc)?;
        project.parts.get_mut::<Bank>()?.0.remove(&args.doc);
        Ok(())
    }
}

fn duplicate() -> AppError {
    AppError::invalid("A file with that name already exists")
}

fn publish(project: &mut Project, f: File) -> Result<DocId> {
    project.parts.get::<MapSession>()?;
    let is_new = f.saved.is_none();
    if let Some(doc) = find(project, &f.path) {
        return if is_new { Err(duplicate()) } else { Ok(doc) };
    }
    if is_new && project.parts.get::<ProjectModel>()?.files.fs().exists(&f.path) {
        return Err(duplicate());
    }
    let doc = project.open_doc(DocKey::new("map", f.path.as_str()), UnsavedRule::Differs)?;
    if !project.parts.contains::<Bank>() {
        project.parts.insert(Bank::default());
    }
    project.parts.get_mut::<Bank>()?.0.insert(doc, f);
    if is_new {
        project.mark_unsaved(doc)
    }
    Ok(doc)
}

#[derive(Deserialize, TS)]
pub(super) struct OpenList {
    kind: ListKind,
    path: String,
}

pub(super) fn source(project: &Project) -> Result<(ProjectModel, ReadOptions)> {
    let model = project.parts.get::<ProjectModel>()?.clone();
    let options = read_options(containers_game(model.descriptor.project_type)?, &project.shared.get::<Settings>());
    Ok((model, options))
}

pub(super) fn open(cx: TaskContext, args: OpenList) -> Result<DocId> {
    let requested = VfsPath::new(&args.path)?;
    let (existing, model, options) = cx.read(|project| {
        let (model, options) = source(project)?;
        let existing = find(project, &requested);
        if let Some(doc) = existing {
            if file(project, doc)?.kind != args.kind {
                return Err(AppError::invalid("Wrong list type"));
            }
        }
        Ok((existing, model, options))
    })?;
    if let Some(doc) = existing {
        return Ok(doc);
    }
    let entry = model
        .locator
        .list(args.kind.kind())
        .iter()
        .find(|e| e.path == requested)
        .ok_or_else(|| AppError::invalid("The list is not in this project"))?;
    let bytes = model.files.fs().read(&entry.path)?;
    let (content, compression) = Content::read(args.kind, &bytes, &options)?;
    let content = Arc::new(content);
    let saved = Some(Saved { content: content.clone(), bytes });
    cx.edit(|project| publish(project, File { kind: args.kind, path: entry.path.clone(), saved, content, compression }))
}

/// Use open missions first, including edits. Read other missions in the background,
/// keeping just the known block numbers, without opening any more documents.
pub(super) fn blocks(cx: TaskContext, _: ()) -> Result<BTreeMap<String, u8>> {
    let (model, options, open) = cx.read(|project| {
        let (model, options) = source(project)?;
        let open = bank(project)
            .into_iter()
            .flat_map(|b| b.0.values())
            .filter(|f| f.kind == ListKind::Threads)
            .map(|f| (f.path.clone(), f.content.clone()))
            .collect::<BTreeMap<_, _>>();
        Ok((model, options, open))
    })?;
    let mut known = BTreeMap::new();
    let mut remember = |content: &Content| {
        if let Content::Threads(t) = content {
            for m in &t.maps {
                known.entry(m.name.clone()).or_insert(m.block);
            }
        }
    };
    for file in open.values() {
        remember(file)
    }
    for file in model.locator.list(FileKind::AiThreadInfos) {
        cx.check()?;
        if open.contains_key(&file.path) {
            continue;
        }
        let bytes = model.files.fs().read(&file.path);
        if let Ok((file, _)) = bytes.and_then(|b| Content::read(ListKind::Threads, &b, &options)) {
            remember(&file);
        }
    }
    Ok(known)
}

#[derive(Deserialize, TS)]
pub(super) enum Create {
    Entry { source: Revision, name: String },
    Threads { mission: u32, template: Option<DocId> },
}

fn entry_path(path: &VfsPath, name: &str) -> Result<VfsPath> {
    let valid = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    let mut parts = name.split('_');
    let id = parts.next().unwrap_or("");
    if name.len() > 100
        || !id.starts_with(['e', 'i'])
        || !valid(&id[1..])
        || parts.next().is_some_and(|s| !valid(s))
        || parts.next().is_some()
    {
        return Err(AppError::invalid("Use e or i followed by digits and an optional numeric suffix"));
    }
    let mut folder = path.parent();
    if !folder.file_name().eq_ignore_ascii_case("entryfilelist") && name.len() >= 7 {
        folder = folder.parent().join(&name[..7])?;
    }
    let suffix = if path.key().ends_with(".dcx") { ".entryfilelist.dcx" } else { ".entryfilelist" };
    folder.join(&format!("{name}{suffix}"))
}

pub(super) fn create(project: &mut Project, args: Create) -> Result<DocId> {
    let (kind, path, content, compression) = match args {
        Create::Entry { source, name } => {
            project.check_version(source.doc, source.version)?;
            let f = file(project, source.doc)?;
            if f.kind != ListKind::Entry {
                return Err(AppError::invalid("Select an entry file list"));
            }
            (f.kind, entry_path(&f.path, &name)?, f.content.clone(), f.compression)
        }
        Create::Threads { mission, template } => {
            if mission > 9999 || project.parts.get::<ProjectModel>()?.descriptor.project_type != ProjectType::AC6 {
                return Err(AppError::invalid("Expected a four-digit Armored Core VI mission number"));
            }
            let compression = if let Some(doc) = template {
                let f = file(project, doc)?;
                if f.kind != ListKind::Threads {
                    return Err(AppError::invalid("Select an AI thread file"));
                }
                f.compression
            } else {
                DcxType::DcxKrak
            };
            (
                ListKind::Threads,
                VfsPath::new(&format!("/map/aithreadinfo/{mission:04}.aith.dcx"))?,
                Arc::new(Content::Threads(Threads::new(Aith::default()))),
                compression,
            )
        }
    };
    publish(project, File { kind, path, content, saved: None, compression })
}
