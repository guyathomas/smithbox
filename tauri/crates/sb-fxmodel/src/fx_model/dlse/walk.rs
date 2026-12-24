//! What a file has, whatever it is in.

use sb_fx::ffxdlse::{FxEffect as Effect, Param, ParamBody, ParamList, Variant};

/// An effect of a file, and what a file that holds several has beside it.
pub(super) struct Whole<'a> {
    pub effect: &'a Effect,
    pub variant: Option<&'a Variant>,
}

/// The effects of a file: itself, or those that it holds.
pub(super) fn effects(effect: &Effect) -> Vec<Whole<'_>> {
    fn add<'a>(effect: &'a Effect, variant: Option<&'a Variant>, found: &mut Vec<Whole<'a>>) {
        match &effect.variants {
            Some(variants) => variants.iter().for_each(|variant| add(&variant.effect, Some(variant), found)),
            None => found.push(Whole { effect, variant }),
        }
    }
    let mut found = Vec::new();
    add(effect, None, &mut found);
    found
}

pub(super) fn effects_mut(effect: &mut Effect) -> Vec<&mut Effect> {
    if effect.variants.is_none() {
        return vec![effect];
    }
    effect.variants.iter_mut().flatten().flat_map(|variant| effects_mut(&mut variant.effect)).collect()
}

/// The lists of an effect and of its actions, without those of calls.
pub(super) fn lists(effect: &Effect) -> impl Iterator<Item = &ParamList> {
    let actions = effect.state_map.states.iter().flat_map(|state| &state.actions);
    [&effect.param_list1, &effect.param_list2].into_iter().chain(actions.map(|action| &action.param_list))
}

fn lists_mut(effect: &mut Effect) -> impl Iterator<Item = &mut ParamList> {
    let actions = effect.state_map.states.iter_mut().flat_map(|state| &mut state.actions);
    [&mut effect.param_list1, &mut effect.param_list2].into_iter().chain(actions.map(|action| &mut action.param_list))
}

/// Calls the function with every param of an effect, those in calls and in other params too.
pub(super) fn each_param(effect: &Effect, visit: &mut impl FnMut(&Param)) {
    fn step(param: &Param, visit: &mut impl FnMut(&Param)) {
        visit(param);
        match &param.body {
            ParamBody::Param82 { param, .. } | ParamBody::Param84 { param, .. } => step(param, visit),
            ParamBody::Param37 { param_list, .. } | ParamBody::Param38 { param_list, .. } => {
                param_list.params.iter().for_each(|param| step(param, visit));
            }
            _ => {}
        }
    }
    lists(effect).flat_map(|list| &list.params).for_each(|param| step(param, visit));
}

pub(super) fn each_param_mut(effect: &mut Effect, visit: &mut impl FnMut(&mut Param)) {
    fn step(param: &mut Param, visit: &mut impl FnMut(&mut Param)) {
        visit(param);
        match &mut param.body {
            ParamBody::Param82 { param, .. } | ParamBody::Param84 { param, .. } => step(param, visit),
            ParamBody::Param37 { param_list, .. } | ParamBody::Param38 { param_list, .. } => {
                param_list.params.iter_mut().for_each(|param| step(param, visit));
            }
            _ => {}
        }
    }
    lists_mut(effect).flat_map(|list| &mut list.params).for_each(|param| step(param, visit));
}
