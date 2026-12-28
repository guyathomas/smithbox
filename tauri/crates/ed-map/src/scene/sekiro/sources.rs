//! Snapshot the current files under the project lock. Read the relevant collisions only
//! while EDGE points or walls are shown. Its Havok document may change independently of the WALL.
use sb_contract::{DocId, Project, ProjectType, Result, TaskContext};
use sb_havok::HavokDocument;
use sb_mapfiles::{Edge, NoJumpWall, Wall};
use sb_settings::{RenderFilter, Settings};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::{Highlight, Input};
use crate::companion::sekiro;
use crate::havok_banks::{read_files, HavokFiles};
use crate::scene::snapshot::Snapshot;
use crate::session::FileKind;

#[derive(Default)]
pub(in crate::scene) struct Sources {
    edges: Vec<(u32, String)>,
    records: Vec<((DocId, String), Input)>,
}

fn edge_key(map: DocId, name: &str) -> (DocId, String) {
    (map, name.to_ascii_lowercase())
}

fn low(map: &str, model: &str) -> Option<String> {
    Some(format!("l{}_{}.hkx.dcx", map.get(1..)?, model.get(1..)?).to_ascii_lowercase())
}

fn high(low: &str) -> String {
    format!("h{}", &low[1..])
}

fn optional<T>(model: &str, read: Result<Option<Arc<T>>>) -> Option<Arc<T>> {
    match read {
        Ok(value) => value,
        Err(e) => {
            tracing::warn!("Couldn't display Sekiro companion for {model}: {e}");
            None
        }
    }
}

#[derive(Clone)]
struct Documents {
    edge: Option<Arc<Edge>>,
    wall: Option<Arc<Wall>>,
    no_jump: Option<Arc<NoJumpWall>>,
}

impl Sources {
    pub fn of(
        project: &Project,
        game: ProjectType,
        snapshot: &Snapshot,
        settings: &Settings,
        highlight: Option<&Highlight>,
    ) -> Self {
        let mut result = Self::default();
        let edges = settings.map_editor.MapEditor_BasicFilter_EdgePoint;
        let walls = settings.map_editor.MapEditor_BasicFilter_Wall;
        if game != ProjectType::SDT || !(edges || walls) {
            return result;
        }
        let bank = project.parts.get::<HavokFiles>().ok();
        for map in &snapshot.maps {
            let mut files = HashMap::new();
            let present: HashSet<_> = bank
                .into_iter()
                .flat_map(|b| b.of(map.id, FileKind::Collision))
                .map(|file| file.name().to_ascii_lowercase())
                .collect();
            for (&id, item) in &map.items {
                let Some(model) = item.model.as_deref().filter(|m| m.len() > 1) else { continue };
                if item.filter == RenderFilter::Object && edges {
                    result.edges.push((id, model.to_owned()));
                } else if item.filter == RenderFilter::Collision {
                    let (map_id, name) = edge_key(map.id, model);
                    let Some(low) = low(&map.name, model) else { continue };
                    let files = files.entry(name.clone()).or_insert_with(|| Documents {
                        edge: if edges { optional(model, sekiro::edge(project, map_id, model)) } else { None },
                        wall: if walls { optional(model, sekiro::wall(project, map_id, model)) } else { None },
                        no_jump: if walls { optional(model, sekiro::no_jump(project, map_id, model)) } else { None },
                    });
                    let selected = highlight.filter(|h| h.map == map_id && h.model == name).map(|h| h.entry);
                    let hi = (map_id, high(&low));
                    let key = (map_id, low);
                    let input = Input {
                        id,
                        edge: files.edge.clone(),
                        wall: files.wall.clone(),
                        no_jump: files.no_jump.clone(),
                        selected,
                        low: snapshot.edits.get(&key).cloned(),
                        request: present.contains(&key.1),
                        high: snapshot.edits.get(&hi).filter(|_| edges).cloned(),
                        high_request: edges && present.contains(&hi.1),
                    };
                    if input.edge.is_some() || input.request || input.high_request {
                        result.records.push((key, input));
                    }
                }
            }
        }
        result
    }

    pub(super) fn load(self, cx: &TaskContext, objects: &mut HashMap<String, Option<Arc<Edge>>>) -> Result<Vec<Input>> {
        let mut names = HashMap::<DocId, HashSet<String>>::new();
        for ((map, name), input) in &self.records {
            if input.request && input.low.is_none() {
                names.entry(*map).or_default().insert(name.clone());
            }
            if input.high_request && input.high.is_none() {
                names.entry(*map).or_default().insert(high(name));
            }
        }
        let mut fetched = HashMap::<_, Arc<HavokDocument>>::new();
        for (map, list) in names {
            cx.check()?;
            let list: Vec<_> = list.into_iter().collect();
            for (name, document) in read_files(cx, map, FileKind::Collision, Some(&list))? {
                fetched.insert((map, name.to_ascii_lowercase()), document);
            }
        }
        let mut records = Vec::with_capacity(self.records.len() + self.edges.len());
        for (key, mut input) in self.records {
            if input.request {
                input.low = input.low.or_else(|| fetched.get(&key).cloned());
            } else {
                input.low = None;
            }
            if input.high_request {
                input.high = input.high.or_else(|| fetched.get(&(key.0, high(&key.1))).cloned());
            } else {
                input.high = None;
            }
            records.push(input);
        }
        for (id, model) in self.edges {
            cx.check()?;
            let edge = objects
                .entry(model.to_ascii_lowercase())
                .or_insert_with(|| optional(&model, sekiro::object_edge(cx, &model)));
            if edge.is_some() {
                records.push(Input { id, edge: edge.clone(), ..Default::default() });
            }
        }
        Ok(records)
    }
}

#[test]
fn low_layer_uses_map_and_model_digits() {
    assert_eq!(high(&low("m10_00_00_00", "h000100").unwrap()), "h10_00_00_00_000100.hkx.dcx");
    assert_eq!(low("m10_00_00_00", "h000100").as_deref(), Some("l10_00_00_00_000100.hkx.dcx"));
}
