//! Effect comparison and dependency repair shared with the merge of whole mods.
use std::collections::{BTreeMap, BTreeSet};

use sb_contract::Result;
use sb_fx::fxr3::Fxr;
use sb_fxmodel::fx_model::{diff, usage, FxEffect, FxrEffect};
use sb_io::SoulsFile;

use crate::core::{binders, GameFormat, ResourceKind};

/// Write an FXR3 from scratch. In particular, preserving the source would also preserve
/// differences in table layout introduced by another writer.
fn canonical(effect: &FxEffect) -> Result<Vec<u8>> {
    let FxEffect::Fxr(effect) = effect else { return Ok(effect.to_bytes()?) };
    let old = effect.fxr();
    let mut copy = Fxr::new(effect.game(), old.id);
    copy.minor = old.minor;
    copy.version = old.version;
    copy.component_bounds_from_last = old.component_bounds_from_last;
    copy.states.clone_from(&old.states);
    copy.root.clone_from(&old.root);
    copy.sfx_references.clone_from(&old.sfx_references);
    copy.external_values1.clone_from(&old.external_values1);
    copy.external_values2.clone_from(&old.external_values2);
    Ok(copy.to_bytes()?)
}

pub(super) fn same(format: &GameFormat, left: &[u8], right: &[u8]) -> bool {
    if left == right {
        return true;
    }
    let (Ok(a), Ok(b)) = (format.read(left, false), format.read(right, false)) else { return false };
    let (Ok(ca), Ok(cb)) = (canonical(&a), canonical(&b)) else { return false };
    ca == cb || diff(&a, &b).is_empty()
}

#[derive(Clone, Default)]
pub(super) struct Uses {
    pub targets: BTreeSet<i32>,
    pub resources: Vec<(Option<ResourceKind>, i32)>,
}

impl Uses {
    pub fn of(effect: &FxEffect) -> Self {
        let FxEffect::Fxr(e) = effect else {
            return Self {
                targets: usage::targets(effect).into_iter().collect(),
                resources: usage::resources(effect)
                    .iter()
                    .filter_map(|name| binders::resource_key(name).map(|key| (None, key.id)))
                    .collect(),
            };
        };
        let mut uses = Self::default();
        let mut nodes = vec![&e.fxr().root];
        while let Some(node) = nodes.pop() {
            if node.r#type == 2001 {
                let proxies = node.actions.iter().filter(|a| a.r#type == 132).filter_map(|a| a.fields1.first());
                uses.targets.extend(proxies.map(|&id| id as i32).filter(|&id| id > 0));
            }
            nodes.extend(&node.children);
        }
        for r in e.fxr().resources(e.schema(), e.game()).unwrap_or_default() {
            if let Some(kind) = ResourceKind::from_schema(&r.kind.to_ascii_lowercase()) {
                let item = (Some(kind), r.id);
                if r.id > 0 && !uses.resources.contains(&item) {
                    uses.resources.push(item);
                }
            }
        }
        uses
    }
}

/// Only the effects brought in by this merge are retargeted. A proxy node may have
/// multiple calls and a later-format FXR also carries their ids in a sorted header list.
pub(super) fn retarget(format: &GameFormat, mut effect: FxEffect, redirects: &BTreeMap<i32, i32>) -> FxEffect {
    if redirects.is_empty() {
        return effect;
    }
    match &mut effect {
        FxEffect::Fxr(e) => {
            let mut fxr = e.fxr().clone();
            let mut nodes = vec![&mut fxr.root];
            while let Some(node) = nodes.pop() {
                if node.r#type == 2001 {
                    for id in node.actions.iter_mut().filter(|a| a.r#type == 132).filter_map(|a| a.fields1.first_mut())
                    {
                        if let Some(&to) = redirects.get(&(*id as i32)) {
                            *id = to as u32;
                        }
                    }
                }
                nodes.extend(&mut node.children);
            }
            for id in &mut fxr.sfx_references {
                if let Some(&to) = redirects.get(id) {
                    *id = to;
                }
            }
            fxr.sfx_references.sort_unstable();
            if let GameFormat::Fxr { schema, game } = format {
                effect = FxrEffect::new(fxr, schema.clone(), *game).into();
            }
        }
        // A new id cannot be the old id of another selected effect, so these never cascade.
        FxEffect::Dlse(e) => {
            for (&from, &to) in redirects {
                e.retarget_calls(from, to);
            }
        }
        FxEffect::Fxr1(e) => {
            for (&from, &to) in redirects {
                e.retarget_calls(from, to);
            }
        }
    }
    effect
}
