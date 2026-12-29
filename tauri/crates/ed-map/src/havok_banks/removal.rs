use sb_contract::{AppError, Changes, DocId, Project, Result, TaskContext};
use sb_edit::Edit;
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

use super::bank::read;
use super::files::{Archive, Content, HavokFile, Place};
use super::steps::{describe_collision, HavokStep};
use super::store::{view_of, HavokFiles};
use crate::session::{FileKind, MapSession};

/// What [`remove_collisions`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
pub struct Removal {
    pub removed: Vec<String>,
    /// The last file of its binder, which stays: new collision is made like it.
    pub kept: Vec<String>,
    /// Null when nothing was removed.
    pub changes: Option<Changes>,
}

/// Removes collision files from a map, as one step (`RemoveMapCollision`). The binders are written when the map is saved.
/// Loose files stay unless they are new, as the game's own can't be removed by a project.
pub fn remove_collisions(cx: &TaskContext, map: DocId, names: &[String]) -> Result<Removal> {
    let prepared = prepare_removal(cx, map, names)?;
    cx.edit(|project| prepared.run(project))
}

/// The original bytes are read on the worker. The caller can check its
/// selection and pending brushes in the same project edit as the removal.
pub struct PreparedRemoval {
    map: DocId,
    names: Vec<String>,
    changes: u64,
    archives: Vec<(DocId, Option<u32>)>,
}

fn versions(project: &Project, map: DocId) -> Result<Vec<(DocId, Option<u32>)>> {
    Ok(project
        .parts
        .get::<HavokFiles>()?
        .archives(map, FileKind::Collision)
        .into_iter()
        .map(|(doc, _)| (doc, project.documents().version(doc)))
        .collect())
}

/// Retains damaged files as raw bytes when needed for undo.
pub fn prepare_removal(cx: &TaskContext, map: DocId, names: &[String]) -> Result<PreparedRemoval> {
    let (changes, archives) = cx.read(|p| Ok((p.parts.get::<MapSession>()?.map(map)?.changes(), versions(p, map)?)))?;
    let is_wanted = |file: &HavokFile| names.iter().any(|name| file.is_named(name));
    // What they have, for an undo
    read(cx, map, FileKind::Collision, &is_wanted, true)?;
    Ok(PreparedRemoval { map, names: names.to_vec(), changes, archives })
}

impl PreparedRemoval {
    pub fn run(self, project: &mut Project) -> Result<Removal> {
        let Self { map, names, changes, archives } = self;
        if project.parts.get::<MapSession>()?.map(map)?.changes() != changes || versions(project, map)? != archives {
            return Err(AppError::refused("The map or its collision changed while reading the files to remove"));
        }
        let is_wanted = |file: &HavokFile| names.iter().any(|name| file.is_named(name));
        let view = view_of(project, map)?;
        let words = project.shared.get::<Localization>();
        let (mut changes, mut removal) = (Vec::new(), Removal::default());
        for (doc, archive) in project.parts.get::<HavokFiles>()?.archives(map, FileKind::Collision) {
            let mut files: Vec<_> = removable(archive).filter(|file| is_wanted(file)).collect();
            if let Place::Binder(path) = &archive.place {
                if !files.is_empty() && files.len() == archive.there().count() {
                    let kept = files.remove(0).name();
                    tracing::info!(
                        "{}",
                        words.format("MAP_CollisionEditor_Cleanup_Kept_Last", &[&kept, &path.as_str()])
                    );
                    removal.kept.push(kept.to_owned());
                }
            }
            for file in files {
                changes.push((doc, file.name().to_owned(), Content::Absent));
                removal.removed.push(file.name().to_owned());
            }
        }
        if let Some(step) = HavokStep::new(view, changes, describe_collision(project)) {
            removal.changes = Some(step.run(project)?);
        }
        Ok(removal)
    }
}

/// A file that couldn't be read at all isn't, since it couldn't come back.
fn removable(archive: &Archive) -> impl Iterator<Item = &HavokFile> {
    let is_loose = matches!(archive.place, Place::Folder(_));
    archive.there().filter(move |file| match file.content {
        Content::Stored => false,
        _ => !is_loose || matches!(file.saved, Content::Absent),
    })
}
