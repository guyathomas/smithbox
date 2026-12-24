use std::sync::Arc;

use sb_contract::{AppError, DocId, Registry};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::bank::HavokBank;
use super::files::Content;
use super::nav_data::NavDataBank;
use super::removal::remove_collisions;
use super::store::HavokFiles;
use crate::session::{FileKind, MapBank, MapSession};

#[derive(Debug, Deserialize, TS)]
struct FilesOf {
    map: DocId,
    /// `Collision` or `Navmesh`.
    kind: FileKind,
}

#[derive(Debug, Deserialize, TS)]
struct RemoveCollisions {
    map: DocId,
    names: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub enum HavokFileState {
    Unread,
    Read,
    /// It can't be read. Why is in the log.
    Broken,
}

/// A row of the files of a map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HavokFileItem {
    pub name: String,
    pub state: HavokFileState,
    pub is_unsaved: bool,
    /// The game's own binder doesn't have it.
    pub is_added: bool,
}

pub fn register(r: &mut Registry) {
    r.service::<dyn MapBank>(Arc::new(HavokBank(FileKind::Collision)));
    r.service::<dyn MapBank>(Arc::new(HavokBank(FileKind::Navmesh)));
    r.service::<dyn MapBank>(Arc::new(NavDataBank(FileKind::NVA)));
    r.service::<dyn MapBank>(Arc::new(NavDataBank(FileKind::NVVA)));

    r.query("map/havok/files", |project, args: FilesOf| {
        project.parts.get::<MapSession>()?.map(args.map)?;
        if !matches!(args.kind, FileKind::Collision | FileKind::Navmesh) {
            return Err(AppError::invalid("Only collision and nav meshes are Havok files"));
        }
        let item = |file: &super::HavokFile| HavokFileItem {
            name: file.name().to_owned(),
            state: match file.content {
                _ if file.is_broken => HavokFileState::Broken,
                Content::Stored => HavokFileState::Unread,
                _ => HavokFileState::Read,
            },
            is_unsaved: file.is_unsaved(),
            is_added: !file.is_in_game,
        };
        Ok(project.parts.get::<HavokFiles>()?.of(args.map, args.kind).map(item).collect::<Vec<_>>())
    });
    r.task("map/collision/remove", |cx, args: RemoveCollisions| remove_collisions(&cx, args.map, &args.names));
}
