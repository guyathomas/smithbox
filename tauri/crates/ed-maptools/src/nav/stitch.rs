//! A stitch preview is valid only for the exact navigation data and neighbouring
//! tiles used by Find. Apply changes connections and optionally their gates together.

use super::{
    data::{stale, Edited},
    Session,
};
use ed_map::{
    companion::navigation,
    session::{FileKind, MapSession},
};
use indexmap::{IndexMap, IndexSet};
use sb_contract::{AppError, DocId, Project, Result, TaskContext};
use sb_navmesh::{
    nav_model::{gates, NavigationMap},
    nav_stitch::{self, Parameters, Plan, PlanOptions},
};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, sync::Arc};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Scope {
    All,
    Picked,
    Model,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Search {
    pub scope: Scope,
    pub neighbours: bool,
    pub create_nvcs: bool,
    pub open_only: bool,
    pub separation: f32,
    pub step: f32,
    pub overlap: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Apply {
    pub search: Search,
    pub remove_broken: bool,
    pub add_new: bool,
    pub update_gates: bool,
    pub join: f32,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Stitch {
    pub search: Search,
    pub checked: usize,
    pub broken: usize,
    pub added: usize,
    pub in_map: usize,
    pub reverse: usize,
    pub cross: usize,
    pub neighbours: Vec<String>,
    pub created: Vec<String>,
    pub list: Vec<String>,
    pub more: bool,
}

pub struct Neighbours {
    candidates: HashSet<String>,
    loaded: IndexMap<String, DocId>,
    pub snapshots: IndexMap<String, navigation::Snapshot>,
}

impl Neighbours {
    fn loaded(project: &Project, candidates: &HashSet<String>) -> Result<IndexMap<String, DocId>> {
        Ok(project
            .parts
            .get::<MapSession>()?
            .maps()
            .iter()
            .filter(|open| {
                candidates.contains(open.name())
                    && navigation::has_nva(open)
                    && open.files().iter().any(|file| file.kind == FileKind::Navmesh)
            })
            .map(|open| (open.name().to_owned(), open.id()))
            .collect())
    }
    pub fn read(cx: &TaskContext, map: &NavigationMap, include: bool, create: bool) -> Result<Self> {
        let mut candidates = HashSet::new();
        if include && map.profile.has_nvc {
            candidates.extend(map.nvcs.iter().map(|f| f.opposite(&map.map_id).to_owned()));
            if create {
                candidates.extend(nav_stitch::grid_neighbours(&map.map_id));
            }
            candidates.remove(&map.map_id);
        }
        let loaded = cx.read(|p| Self::loaded(p, &candidates))?;
        let mut snapshots = IndexMap::new();
        for (name, id) in &loaded {
            cx.check()?;
            let snapshot = navigation::Snapshot::read(cx, *id)?.ok_or_else(stale)?;
            snapshots.insert(name.clone(), snapshot);
        }
        Ok(Self { candidates, loaded, snapshots })
    }
    pub fn get(&self, name: &str) -> Option<&NavigationMap> {
        self.snapshots.get(name).map(navigation::Snapshot::data)
    }
    pub fn matches(&self, project: &Project) -> bool {
        Self::loaded(project, &self.candidates).is_ok_and(|maps| maps == self.loaded)
            && self.snapshots.values().all(|s| s.matches(project))
    }
}

pub struct Preview {
    pub summary: Stitch,
    plan: Plan,
    scope: Option<i32>,
    neighbours: Neighbours,
}

impl Preview {
    pub fn matches(&self, p: &Project) -> bool {
        self.neighbours.matches(p)
    }
    pub fn is_selected(&self, s: &Session) -> bool {
        let Ok(map) = s.source.modern() else { return false };
        self.plan.map_id == map.map_id
            && s.display.shown
            && self.plan.set == s.display.set()
            && selected(s, self.summary.search.scope).is_ok_and(|id| id == self.scope)
    }
}

fn selected(s: &Session, scope: Scope) -> Result<Option<i32>> {
    let map = s.source.modern()?;
    let i = match scope {
        Scope::All => return Ok(None),
        Scope::Picked => s.picked()?.face.entry,
        Scope::Model => {
            let selected = s.selected.ok_or_else(|| AppError::invalid("Select a navigation model"))?;
            let model = map
                .models()
                .into_iter()
                .find(|m| m.n_entry == selected || m.o_entry == Some(selected) || m.quarters.contains(&selected))
                .ok_or_else(stale)?;
            if !model.quarters.is_empty() {
                return Err(AppError::invalid("Pick a quarter to stitch"));
            }
            model.entry(s.display.set()).ok_or_else(|| AppError::invalid("No model in the selected set"))?
        }
    };
    if !s.source.in_set(i, s.display.set()) {
        return Err(stale());
    }
    Ok(Some(map.navmeshes()[i].name_id))
}

pub fn find(cx: &TaskContext, s: &Session, search: Search) -> Result<Arc<Preview>> {
    let text = cx.shared().get::<Localization>();
    let map = s.source.modern()?;
    if !s.display.shown {
        return Err(AppError::invalid(text.get("MAP_Navigation_Stitch_Needs_Overlay")));
    }
    if !(0.01..=1.).contains(&search.separation)
        || !(0.05..=3.).contains(&search.step)
        || !(0.0..=0.5).contains(&search.overlap)
    {
        return Err(AppError::invalid("Invalid stitch parameters"));
    }
    let scope = selected(s, search.scope)?;
    let options = PlanOptions {
        parameters: Parameters {
            max_separation: search.separation,
            max_step_height: search.step,
            min_overlap: search.overlap,
            ..Default::default()
        },
        only_name_id: scope,
        open_edges_only: search.open_only,
        create_nvcs: search.neighbours && search.create_nvcs && map.profile.has_nvc,
    };
    let neighbours = Neighbours::read(cx, map, search.neighbours, options.create_nvcs)?;
    let plan = nav_stitch::plan(map, s.display.set(), |name| neighbours.get(name), &options)?;
    let mut list = Vec::new();
    const LIMIT: usize = 200;
    for (broken, gap) in plan.broken.iter().take(LIMIT) {
        let pair = &broken.pair;
        let file = broken.nvc.map_or("NVA", |i| &map.nvcs[i].name);
        let gap = if *gap == f32::MAX {
            text.get("MAP_Navigation_Stitch_List_Bad_Index").to_owned()
        } else {
            format!("{gap:.2} m")
        };
        list.push(text.format(
            "MAP_Navigation_Stitch_List_Broken",
            &[
                &file,
                &(pair.name_a as u32),
                &pair.face_a,
                &pair.edge_a,
                &(pair.name_b as u32),
                &pair.face_b,
                &pair.edge_b,
                &gap,
            ],
        ));
    }
    for pair in plan.added.iter().take(LIMIT) {
        list.push(text.format(
            "MAP_Navigation_Stitch_List_Added",
            &[
                &pair.map_a,
                &(pair.name_a as u32),
                &pair.face_a,
                &pair.edge_a,
                &pair.map_b,
                &(pair.name_b as u32),
                &pair.face_b,
                &pair.edge_b,
            ],
        ));
    }
    let summary = Stitch {
        search,
        checked: plan.checked,
        broken: plan.broken.len(),
        added: plan.added.len(),
        in_map: plan.added_in_map(),
        reverse: plan.missing_reverse,
        cross: plan.added_cross_map(),
        neighbours: plan.neighbours.clone(),
        created: plan.new_nvcs.clone(),
        list,
        more: plan.broken.len() > LIMIT || plan.added.len() > LIMIT,
    };
    Ok(Arc::new(Preview { plan, summary, scope, neighbours }))
}

pub fn apply(cx: &TaskContext, s: &Session, apply: &Apply) -> Result<(Option<Edited>, String)> {
    let preview =
        s.stitch.as_ref().filter(|p| p.is_selected(s) && p.summary.search == apply.search).ok_or_else(stale)?;
    if !(0.5..=20.).contains(&apply.join) || !(apply.remove_broken || apply.add_new) {
        return Err(AppError::invalid("Invalid stitch selection"));
    }
    let plan = &preview.plan;
    let mut map = s.source.modern()?.clone();
    if apply.add_new {
        for name in &plan.new_nvcs {
            let other = if name.get(..12) == Some(map.map_id.as_str()) { name.get(13..) } else { name.get(..12) };
            let other = other.and_then(|name| preview.neighbours.get(name)).ok_or_else(stale)?;
            map.nvcs.push(nav_stitch::new_nvc(name, &map, other));
        }
    }
    let change = nav_stitch::apply(&mut map, plan, apply.remove_broken, apply.add_new);
    let text = cx.shared().get::<Localization>();
    let mut message = text.format("MAP_Navigation_Stitch_Applied", &[&change.dropped, &change.changed]);
    if apply.update_gates {
        let mut pairs = IndexSet::new();
        let mut push = |a: i32, b: i32| {
            if let (Some(i), Some(j)) = (map.find_navmesh(a), map.find_navmesh(b)) {
                if i != j {
                    pairs.insert((i.min(j), i.max(j)));
                }
            }
        };
        if apply.remove_broken {
            for (item, _) in &plan.broken {
                if item.nvc.is_none() {
                    push(item.pair.name_a, item.pair.name_b)
                }
            }
        }
        if apply.add_new {
            for p in &plan.added {
                if p.map_a == map.map_id && p.map_b == map.map_id {
                    push(p.name_a, p.name_b)
                }
            }
        }
        if !pairs.is_empty() {
            let matrices = (0..map.navmeshes().len()).map(|i| s.source.to_map(i)).collect::<Result<Vec<_>>>()?;
            let pairs = Vec::from_iter(pairs);
            gates::rebuild_pairs(&mut map, &pairs, &|i, _| matrices[i], apply.join)?;
            message.push(' ');
            message.push_str(&text.format("MAP_Navigation_Stitch_Gates_Updated", &[&pairs.len()]));
        }
    }
    let changed = change.dropped != 0 || change.changed != 0;
    Ok((changed.then(|| Edited::Havok(Box::new(map))), message))
}
