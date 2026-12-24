use sb_contract::{Changes, DocId, Result, TaskContext};
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

use super::bank::read;
use super::files::{Archive, Content, HavokFile, Place};
use super::steps::{describe_collision, HavokStep};
use super::store::{view_of, HavokFiles};
use crate::session::FileKind;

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
    let is_wanted = |file: &HavokFile| names.iter().any(|name| file.is_named(name));
    // What they have, for an undo
    read(cx, map, FileKind::Collision, &is_wanted, true)?;
    cx.edit(|project| {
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
    })
}

/// A file that couldn't be read at all isn't, since it couldn't come back.
fn removable(archive: &Archive) -> impl Iterator<Item = &HavokFile> {
    let is_loose = matches!(archive.place, Place::Folder(_));
    archive.there().filter(move |file| match file.content {
        Content::Stored => false,
        _ => !is_loose || matches!(file.saved, Content::Absent),
    })
}
