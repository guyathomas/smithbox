//! Behavior variations are shared as *sets*. Keep their judge suffix and
//! reserve the whole block before assigning any references to a new set.
use super::{integer, next, Inputs, Links, ATTACK, BEHAVIOR, NPC};
use sb_contract::{AppError, Result};
use sb_params::Value;
use std::collections::{BTreeMap, BTreeSet};

const VARIATION: &str = "behaviorVariationId";
fn free_variation(taken: &mut BTreeSet<i32>, blocks: &BTreeSet<i32>, base: i32, after: i32) -> Result<i32> {
    let mut candidate = after;
    let error = || AppError::invalid("No free BehaviorParam variation remains.");
    loop {
        candidate = candidate.checked_add(1).ok_or_else(error)?;
        let block = base.checked_add(candidate).filter(|&b| b >= 0).ok_or_else(error)?;
        block.checked_mul(1000).ok_or_else(error)?;
        if !blocks.contains(&block) && taken.insert(candidate) {
            return Ok(candidate);
        }
    }
}

impl Links<'_> {
    pub(super) fn attacks(&mut self, input: &Inputs<'_>) -> Result<()> {
        let (Some(&behavior), Some(&attack)) = (input.params.get(BEHAVIOR), input.params.get(ATTACK)) else {
            return Ok(());
        };
        let mut by_variation = BTreeMap::<i32, Vec<usize>>::new();
        let mut blocks = BTreeSet::new();
        for (i, row) in behavior.rows().iter().enumerate() {
            if let Some(id) = integer(behavior, i, "variationId") {
                by_variation.entry(id).or_default().push(i);
            }
            blocks.insert(row.id / 1000);
        }
        let shared = self.others(VARIATION);
        let mut taken = shared.clone();
        taken.extend(by_variation.keys().copied());
        let variations = self.mine.iter().filter_map(|&i| integer(self.npc, i, VARIATION)).collect::<Vec<_>>();
        taken.extend(variations.iter().copied());
        let mut seen = BTreeSet::new();
        let mut direct = BTreeSet::<usize>::new();
        let mut rows = Vec::<usize>::new();
        for id in variations.into_iter().filter(|&v| seen.insert(v)) {
            let Some(group) = by_variation.get(&id) else { continue };
            if id <= 0 {
                self.out
                    .stats
                    .notes
                    .push(format!("BehaviorParam variation {id} is the shared default. Its attacks were left alone."));
                continue;
            }
            if !shared.contains(&id) {
                direct.extend(group);
                rows.extend(group);
                continue;
            }
            let block = behavior.rows()[group[0]].id / 1000;
            if group.iter().any(|&i| behavior.rows()[i].id < 0 || behavior.rows()[i].id / 1000 != block) {
                self.out
                    .stats
                    .notes
                    .push(format!("BehaviorParam variation {id} uses unrelated row IDs and cannot be copied."));
                continue;
            }
            let base = block - id;
            let start = match self.copy {
                Some(target) if id / 10 == self.source => target * 10 + id % 10 - 1,
                _ => id,
            };
            let target = free_variation(&mut taken, &blocks, base, start)?;
            let prefix = (target + base) * 1000;
            blocks.insert(target + base);
            for &index in group {
                let new = prefix
                    .checked_add(behavior.rows()[index].id % 1000)
                    .ok_or_else(|| AppError::invalid("No free BehaviorParam ID remains."))?;
                self.out.fork(BEHAVIOR, index, new);
                self.out.change(BEHAVIOR, index, "variationId", Value::I32(target));
                rows.push(index);
            }
            for &index in &self.mine {
                if integer(self.npc, index, VARIATION) == Some(id) {
                    self.out.change(NPC, index, VARIATION, Value::I32(target));
                }
            }
            self.out.stats.variation_forks += 1;
            self.out.stats.behavior_copies += group.len();
        }

        let attack_of = |i: usize| {
            if integer(behavior, i, "refType") != Some(0) {
                return None;
            }
            integer(behavior, i, "refId").filter(|&id| id > 0)
        };
        let mut used =
            (0..behavior.rows().len()).filter(|i| !direct.contains(i)).filter_map(attack_of).collect::<BTreeSet<_>>();
        for key in ["BulletParam", "Bullet"] {
            if let Some(bullet) = input.params.get(key) {
                used.extend((0..bullet.rows().len()).filter_map(|i| integer(bullet, i, "atkId_Bullet")));
            }
        }
        let mut ids = attack.rows().iter().map(|r| r.id).collect();
        let mut done = BTreeMap::new();
        let fields = (0..16).map(|i| format!("hit{i}_Radius")).collect::<Vec<_>>();
        for i in rows {
            let Some(id) = attack_of(i) else { continue };
            let target = if let Some(&target) = done.get(&id) {
                target
            } else {
                let Some(j) = attack.index_of_id(id) else { continue };
                let target = if used.contains(&id) {
                    let target = next(&mut ids, id)?;
                    self.out.fork(ATTACK, j, target);
                    self.out.stats.attack_forks += 1;
                    target
                } else {
                    id
                };
                self.out.scale(ATTACK, attack, j, fields.iter().map(String::as_str), self.scale);
                self.out.stats.attacks += 1;
                done.insert(id, target);
                target
            };
            if target != id {
                self.out.change(BEHAVIOR, i, "refId", Value::I32(target));
            }
        }
        Ok(())
    }
}
