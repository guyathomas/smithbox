//! NpcParam links are resolved by source row and the real model swap, rather
//! than merely by row number. Shared attacks, behavior variations and cameras
//! get new rows. Edits targeting a copied row are made on its detached data.
mod attacks;
mod changes;
use super::havok::mul;
pub use changes::{Plan, Revision, Stats};
use ed_param::bank::ParamBanks;
use sb_contract::{AppError, Project, Result};
use sb_params::{Param, Value};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use ts_rs::TS;

const NPC: &str = "NpcParam";
const THINK: &str = "NpcThinkParam";
const BEHAVIOR: &str = "BehaviorParam";
const ATTACK: &str = "AtkParam_Npc";
const CAMERA: &str = "LockCamParam";
const TABLES: [&str; 7] = [NPC, THINK, BEHAVIOR, ATTACK, CAMERA, "BulletParam", "Bullet"];
const BODY: [&str; 16] = [
    "hitHeight",
    "hitRadius",
    "hitYOffset",
    "hitOffset",
    "chrHitHeight",
    "chrHitRadius",
    "squatMapHitHeight",
    "squatMapHitRadius",
    "squatChrHitHeight",
    "squatChrHitRadius",
    "subHitOffset",
    "subHitHeight",
    "subHitRadius",
    "footIkErrorHeightLimit",
    "wheelRotRadius",
    "lookAtHeightOffset",
];
const SPACING: [&str; 6] = ["nearDist", "midDist", "farDist", "outDist", "target_ArriveDist", "point_ArriveDist"];

#[derive(Clone, Copy, Debug, Deserialize, Serialize, TS, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Groups {
    pub body: bool,
    pub attacks: bool,
    pub camera: bool,
    pub spacing: bool,
}
impl Default for Groups {
    fn default() -> Self {
        Self { body: true, attacks: true, camera: true, spacing: true }
    }
}

pub fn move_id(id: i32, source: i32, target: i32) -> Option<i32> {
    [10_000, 1_000, 100_000, 100]
        .into_iter()
        .find(|&k| id / k == source)
        .and_then(|k| target.checked_mul(k)?.checked_add(id % k))
}

// Matches LuaNpc.CharacterOf. Checking the character list first matters for
// games using multiple ID conventions in the same regulation.
fn character(id: i32, known: &BTreeSet<i32>) -> Option<i32> {
    [10_000, 1_000, 100].into_iter().map(|k| id / k).find(|n| (1000..=9999).contains(n) && known.contains(n))
}
fn integer(p: &Param, index: usize, key: &str) -> Option<i32> {
    p.value(index, p.column(key)?).ok()?.to_i32().ok()
}

pub struct Inputs<'a> {
    pub params: BTreeMap<&'static str, &'a Param>,
    pub characters: &'a BTreeSet<i32>,
}

impl<'a> Inputs<'a> {
    pub fn of(p: &'a Project, characters: &'a BTreeSet<i32>) -> Self {
        let banks = p.parts.get::<ParamBanks>().ok();
        let params = TABLES.into_iter().filter_map(|name| Some((name, banks?.primary.get(name)?.param()))).collect();
        Self { params, characters }
    }

    fn rows(&self, source: i32, own: bool) -> Vec<usize> {
        let Some(&npc) = self.params.get(NPC) else { return vec![] };
        npc.rows()
            .iter()
            .enumerate()
            .filter_map(|(i, r)| {
                let name = character(r.id, self.characters);
                let model = integer(npc, i, "normalChangeModelId").filter(|n| (1..=9999).contains(n)).or(name);
                (model == Some(source) && (!own || name == Some(source))).then_some(i)
            })
            .collect()
    }

    pub fn animation_source(&self, source: i32) -> i32 {
        self.rows(source, true)
            .into_iter()
            .find_map(|i| {
                integer(self.params[NPC], i, "normalChangeAnimChrId")
                    .filter(|n| (1..=9999).contains(n) && self.characters.contains(n))
            })
            .unwrap_or(source)
    }

    pub fn shared(&self, source: i32) -> Vec<String> {
        let Some(&npc) = self.params.get(NPC) else { return vec![] };
        npc.rows()
            .iter()
            .enumerate()
            .filter_map(|(i, r)| {
                if integer(npc, i, "normalChangeAnimChrId") != Some(source) {
                    return None;
                }
                character(r.id, self.characters).filter(|&n| n != source).map(|n| format!("c{n:04}"))
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    pub fn blocks(&self, source: i32) -> Blocks {
        let Some(&npc) = self.params.get(NPC) else { return Blocks::default() };
        let rows = self.rows(source, true).into_iter().map(|i| npc.rows()[i].id).collect();
        let think = self.params.get(THINK).into_iter().flat_map(|p| p.rows().iter().map(|r| r.id)).collect();
        Blocks { source, rows, think, taken: npc.rows().iter().map(|r| r.id).collect() }
    }

    pub fn plan(&self, source: i32, copy: Option<i32>, scale: f32, groups: Groups) -> Result<Plan> {
        let mut result = Plan::default();
        let Some(&npc) = self.params.get(NPC) else { return Ok(result) };
        let mine = self.rows(source, copy.is_some());
        let think = self.params.get(THINK).copied();
        if let Some(target) = copy {
            let mut taken = BTreeSet::new();
            for &i in &mine {
                let row = npc.rows()[i].id;
                let new = move_id(row, source, target)
                    .ok_or_else(|| AppError::invalid(format!("Cannot move {NPC} {row}.")))?;
                if npc.contains_row(new) || !taken.insert(new) {
                    return Err(AppError::conflict(format!("{NPC} {new} is already taken.")));
                }
                result.fork(NPC, i, new);
                result.stats.npc_copies += 1;
                if integer(npc, i, "normalChangeTexChrId").is_some_and(|id| id <= 0) {
                    result.change(NPC, i, "normalChangeTexChrId", Value::I32(source));
                }
                if npc.column("normalChangeAnimChrId").is_some() {
                    result.change(NPC, i, "normalChangeAnimChrId", Value::I32(-1));
                }
                if let Some((think, j)) = think.and_then(|t| t.index_of_id(row).map(|j| (t, j))) {
                    if think.contains_row(new) {
                        return Err(AppError::conflict(format!("{THINK} {new} is already taken.")));
                    }
                    result.fork(THINK, j, new);
                    result.stats.think_copies += 1;
                }
            }
        }
        for &i in &mine {
            if groups.body && result.scale(NPC, npc, i, BODY, scale) {
                result.stats.body += 1;
                if copy.is_none() && result.stats.body_ids.len() < 8 {
                    result.stats.body_ids.push(npc.rows()[i].id);
                }
            }
            if groups.spacing {
                if let Some((think, j)) = think.and_then(|t| t.index_of_id(npc.rows()[i].id).map(|j| (t, j))) {
                    if result.scale(THINK, think, j, SPACING, scale) {
                        result.stats.spacing += 1;
                    }
                }
            }
        }
        if mine.is_empty() {
            return Ok(result);
        }
        let mut links = Links { npc, mine, source, copy, scale, out: &mut result };
        if groups.attacks {
            links.attacks(self)?;
        }
        if groups.camera {
            if let Some(camera) = self.params.get(CAMERA) {
                links.camera(camera)?;
            }
        }
        Ok(result)
    }
}

#[derive(Default)]
pub struct Blocks {
    source: i32,
    rows: Vec<i32>,
    taken: BTreeSet<i32>,
    think: BTreeSet<i32>,
}
impl Blocks {
    pub fn free(&self, target: i32) -> bool {
        self.rows.iter().all(|&id| {
            move_id(id, self.source, target)
                .is_some_and(|to| !self.taken.contains(&to) && (!self.think.contains(&id) || !self.think.contains(&to)))
        })
    }
}

struct Links<'a> {
    npc: &'a Param,
    mine: Vec<usize>,
    source: i32,
    copy: Option<i32>,
    scale: f32,
    out: &'a mut Plan,
}

fn next(ids: &mut BTreeSet<i32>, after: i32) -> Result<i32> {
    let mut id = after;
    loop {
        id = id.checked_add(1).ok_or_else(|| AppError::invalid("No free row ID remains."))?;
        if ids.insert(id) {
            return Ok(id);
        }
    }
}
impl Links<'_> {
    fn others(&self, key: &str) -> BTreeSet<i32> {
        let mine = self.mine.iter().copied().collect::<BTreeSet<_>>();
        (0..self.npc.rows().len())
            .filter(|i| self.copy.is_some() || !mine.contains(i))
            .filter_map(|i| integer(self.npc, i, key))
            .collect()
    }
    fn camera(&mut self, camera: &Param) -> Result<()> {
        let Some(field) = ["lockCameraParamId", "lockCamParamId"].into_iter().find(|f| self.npc.column(f).is_some())
        else {
            return Ok(());
        };
        let used = self.others(field);
        let mut ids = camera.rows().iter().map(|r| r.id).collect();
        let mut forks = BTreeMap::new();
        let mut seen = BTreeSet::new();
        for &i in &self.mine {
            let Some(id) = integer(self.npc, i, field).filter(|&id| id > 0) else { continue };
            if seen.insert(id) {
                let Some(j) = camera.index_of_id(id) else { continue };
                if !self.out.scale(CAMERA, camera, j, ["camDistTarget", "chrOrgOffset_Y"], self.scale) {
                    continue;
                }
                self.out.stats.cameras += 1;
                if used.contains(&id) {
                    let target = next(&mut ids, id)?;
                    self.out.fork(CAMERA, j, target);
                    self.out.stats.camera_forks += 1;
                    forks.insert(id, target);
                }
            }
            if let Some(&target) = forks.get(&id) {
                self.out.change(NPC, i, field, Value::I32(target));
            }
        }
        Ok(())
    }
}
