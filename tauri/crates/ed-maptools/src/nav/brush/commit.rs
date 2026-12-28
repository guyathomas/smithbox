use super::super::data::{stale, Body, Edited, Source};
use super::Work;
use sb_contract::{AppError, Result, TaskContext};
use sb_navmesh::{nav_model::FileChange, nav_ngp, nav_nvm, nav_rules::vertex};
use sb_settings::Localization;
use std::{collections::HashMap, sync::Arc};

pub fn commit(cx: &TaskContext, source: &Source, work: &Work) -> Result<(Edited, String)> {
    let text = cx.shared().get::<Localization>();
    let changed = work.edited().collect::<Vec<_>>();
    if changed.is_empty() {
        return Err(stale());
    }
    let count = changed.len();
    let moved: usize = changed.iter().map(|(_, copy)| copy.edit.moved_count()).sum();
    match &source.body {
        Body::Havok(snapshot) => {
            let map = snapshot.data();
            let mut files = Vec::new();
            for (done, (_, copy)) in changed.iter().enumerate() {
                cx.progress(done, count)?;
                let file = map.files.get(&copy.name).ok_or_else(stale)?;
                let (built, result) = vertex::build(&file.document, copy.edit.vertices())?.ok_or_else(|| {
                    AppError::invalid(text.format("MAP_Navigation_Edit_Commit_Failed", &[&copy.name]))
                })?;
                tracing::info!(
                    "{}",
                    text.format(
                        "MAP_Navigation_Edit_Clearance",
                        &[&copy.name, &result.caches, &result.vertices, &result.edges, &result.pairs, &result.skipped]
                    )
                );
                files.push(FileChange {
                    name: copy.name.clone(),
                    before: Some(file.document.clone()),
                    after: Some(Arc::new(built)),
                });
            }
            let mut next = map.clone();
            next.replace_files(&files)?;
            Ok((Edited::Havok(Box::new(next)), text.format("MAP_Navigation_Edit_Committed", &[&count, &moved])))
        }
        Body::Nvm(_, map) => {
            let mut next = map.clone();
            for (done, (_, copy)) in changed.iter().enumerate() {
                cx.progress(done, count)?;
                let before = map.files.get(&copy.name).ok_or_else(stale)?;
                next.files.insert(copy.name.clone(), nav_nvm::with_vertices(before, copy.edit.vertices())?);
            }
            let mut after = HashMap::new();
            let mut boxes = Vec::new();
            for (i, _) in map.rooms.iter().enumerate() {
                if work.changed(i).is_none() {
                    continue;
                }
                let before = map.nvm(i).ok_or_else(stale)?;
                let edited = next.nvm(i).ok_or_else(stale)?;
                boxes.push((i, before, edited));
                after.insert(i, edited);
            }
            let rooms = boxes.len();
            let mcp = map.mcp.as_ref().map(|mcp| nav_nvm::with_room_boxes(map, mcp, boxes));
            let (mcg, nodes) = if let Some(mcg) = &map.mcg {
                let (mcg, nodes) = nav_nvm::with_nodes_following(map, mcg, &after)?;
                (Some(mcg), nodes)
            } else {
                (None, 0)
            };
            let fitted = if mcp == map.mcp { 0 } else { rooms };
            next.mcp = mcp;
            next.mcg = mcg;
            Ok((
                Edited::Nvm(next),
                text.format("MAP_Navigation_Nvm_Edit_Committed", &[&count, &moved, &nodes, &fitted]),
            ))
        }
        Body::Ngp(_, map) => {
            let mut next = map.clone();
            let before = map.ngp.gates.len();
            next.ngp = nav_ngp::with_vertices(&map.ngp, changed.iter().map(|(i, file)| (*i, file.edit.vertices())))?;
            let after = next.ngp.gates.len();
            let key = if after < before {
                "MAP_Navigation_Ngp_Edit_Committed_Gates_Lost"
            } else {
                "MAP_Navigation_Ngp_Edit_Committed"
            };
            Ok((Edited::Ngp(next), text.format(key, &[&count, &moved, &before, &after])))
        }
    }
}
