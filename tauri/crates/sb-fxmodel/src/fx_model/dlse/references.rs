//! The numbers of the effect itself, and of what it refers to: other effects, actions, textures and models.

use super::{walk, DlseEffect};
use sb_fx::ffxdlse::{FxEffect as Effect, ParamBody, ResourceSet};
use std::collections::BTreeSet;

/// By list of the resource set.
type Ids = [BTreeSet<i32>; 5];

/// What an effect uses itself, whatever the effects do that it calls. 0 means that there is none.
fn used(effect: &Effect) -> Ids {
    let [mut models, mut textures, mut actions, mut effects] = [const { BTreeSet::new() }; 4];
    actions.extend(effect.state_map.states.iter().flat_map(|state| &state.actions).map(|action| action.id));
    walk::each_param(effect, &mut |param| {
        match param.body {
            ParamBody::Param41 { unk04 } => models.insert(unk04),
            ParamBody::Param40 { texture_id } => textures.insert(texture_id),
            ParamBody::Param38 { action_id, .. } => actions.insert(action_id),
            ParamBody::Param37 { effect_id, .. } => effects.insert(effect_id),
            _ => false,
        };
    });
    // Nothing is known to belong in the third list
    let mut used = [models, textures, BTreeSet::new(), actions, effects];
    for ids in &mut used {
        ids.remove(&0);
    }
    used
}

fn lists_mut(set: &mut ResourceSet) -> [&mut Vec<i32>; 5] {
    [&mut set.vector1, &mut set.vector2, &mut set.vector3, &mut set.vector4, &mut set.vector5]
}

impl DlseEffect {
    /// Adds the IDs that an effect uses and doesn't list to the ends of its lists, and gives how many there were.
    ///
    /// The lists of the games' files often have more than that, so nothing is ever taken out of them.
    pub fn complete_lists(&mut self) -> usize {
        let mut count = 0;
        for effect in walk::effects_mut(&mut self.file.effect) {
            let used = used(effect);
            for (list, ids) in lists_mut(&mut effect.resource_set).into_iter().zip(used) {
                let missing: Vec<i32> = ids.into_iter().filter(|id| !list.contains(id)).collect();
                count += missing.len();
                list.extend(missing);
            }
        }
        count
    }

    /// Makes every call to an effect one to another effect, and gives how many there were.
    pub fn retarget_calls(&mut self, from: i32, to: i32) -> usize {
        let mut count = 0;
        for effect in walk::effects_mut(&mut self.file.effect) {
            walk::each_param_mut(effect, &mut |param| {
                if let ParamBody::Param37 { effect_id, .. } = &mut param.body {
                    if *effect_id == from {
                        *effect_id = to;
                        count += 1;
                    }
                }
            });
        }
        count
    }
}

/// Sets the id of an effect, and of those that it holds.
pub(super) fn set_id(effect: &mut Effect, id: i32) {
    effect.id = id;
    effect.variants.iter_mut().flatten().for_each(|variant| set_id(&mut variant.effect, id));
}
