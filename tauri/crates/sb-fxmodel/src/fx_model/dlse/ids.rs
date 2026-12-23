//! The ids of the items, in lists and trees that have the shape of the file, and where each item is.

use crate::fx_model::{FxItemKind, ItemId, ItemIds, Place};
use sb_fx::ffxdlse::{Action, FxEffect as Effect, Param, ParamBody, ParamList, State};
use std::collections::HashMap;

/// The ids of a whole effect.
#[derive(Debug, Clone)]
pub(super) struct EffectIds {
    pub root: ItemId,
    /// Of its own two param lists, which are shown as actions.
    pub lists: [ActionIds; 2],
    pub states: Vec<StateIds>,
}

#[derive(Debug, Clone)]
pub(super) struct StateIds {
    pub id: ItemId,
    pub actions: Vec<ActionIds>,
    pub exits: Vec<ItemId>,
}

/// The ids of an action, a call or a param list of the effect, and of the calls in it.
#[derive(Debug, Clone)]
pub(super) struct ActionIds {
    pub id: ItemId,
    /// By param: those of the call that it is, or that it wraps.
    pub calls: Vec<Option<ActionIds>>,
}

impl EffectIds {
    pub fn new(effect: &Effect, ids: &mut ItemIds) -> Self {
        Self {
            root: ids.fresh(),
            lists: [&effect.param_list1, &effect.param_list2].map(|list| ActionIds::new(list, ids)),
            states: effect.state_map.states.iter().map(|state| StateIds::new(state, ids)).collect(),
        }
    }
}

impl StateIds {
    pub fn new(state: &State, ids: &mut ItemIds) -> Self {
        Self {
            id: ids.fresh(),
            actions: state.actions.iter().map(|action| ActionIds::new(&action.param_list, ids)).collect(),
            exits: state.triggers.iter().map(|_| ids.fresh()).collect(),
        }
    }
}

impl ActionIds {
    pub fn new(list: &ParamList, ids: &mut ItemIds) -> Self {
        Self { id: ids.fresh(), calls: list.params.iter().map(|param| Self::of_param(param, ids)).collect() }
    }

    pub fn of_param(param: &Param, ids: &mut ItemIds) -> Option<Self> {
        Call::in_param(param).map(|call| Self::new(call.list, ids))
    }
}

/// What a list of params belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ListKind {
    /// The effect itself: its first or second list.
    Effect(u8),
    /// An action of a state, or a call to one, with its number.
    Action(i32),
    /// A call to another effect, with that one's id.
    EffectCall(i32),
}

/// An action or effect that is called by a param.
pub(super) struct Call<'a> {
    pub kind: ListKind,
    pub list: &'a ParamList,
}

impl<'a> Call<'a> {
    pub fn of_param(param: &'a Param) -> Option<Self> {
        match &param.body {
            ParamBody::Param37 { effect_id, param_list } => {
                Some(Self { kind: ListKind::EffectCall(*effect_id), list: param_list })
            }
            ParamBody::Param38 { action_id, param_list } => {
                Some(Self { kind: ListKind::Action(*action_id), list: param_list })
            }
            _ => None,
        }
    }

    /// The call that a param is, or that it wraps.
    pub fn in_param(param: &'a Param) -> Option<Self> {
        match &param.body {
            ParamBody::Param82 { param, .. } | ParamBody::Param84 { param, .. } => Self::in_param(param),
            _ => Self::of_param(param),
        }
    }
}

fn called_list_mut(param: &mut Param) -> Option<&mut ParamList> {
    match &mut param.body {
        ParamBody::Param37 { param_list, .. } | ParamBody::Param38 { param_list, .. } => Some(param_list),
        ParamBody::Param82 { param, .. } | ParamBody::Param84 { param, .. } => called_list_mut(param),
        _ => None,
    }
}

/// Finds every item. The index of a root is that of its effect in the file.
pub(super) fn index_places(effects: &[EffectIds]) -> HashMap<ItemId, Place> {
    let mut places = HashMap::new();
    let mut add = |kind, parent, index, id| {
        places.insert(id, Place { kind, parent, index });
    };
    let mut actions = Vec::new();
    for (i, effect) in effects.iter().enumerate() {
        add(FxItemKind::Node, None, i, effect.root);
        actions.extend(effect.lists.iter().enumerate().map(|(i, list)| (effect.root, i, list)));
        for (i, state) in effect.states.iter().enumerate() {
            add(FxItemKind::State, Some(effect.root), i, state.id);
            actions.extend(state.actions.iter().enumerate().map(|(i, action)| (state.id, i, action)));
            for (i, &exit) in state.exits.iter().enumerate() {
                add(FxItemKind::Exit, Some(state.id), i, exit);
            }
        }
    }
    while let Some((parent, index, action)) = actions.pop() {
        add(FxItemKind::Action, Some(parent), index, action.id);
        let calls = action.calls.iter().enumerate();
        actions.extend(calls.filter_map(|(i, call)| Some((action.id, i, call.as_ref()?))));
    }
    places
}

/// The way from an effect to a list of params.
pub(super) struct ListPath {
    start: Start,
    /// The index of the param with the call, in each list on the way.
    calls: Vec<usize>,
}

enum Start {
    Effect(usize),
    Action { state: usize, action: usize },
}

impl ListPath {
    /// Finds the way to an action, and the index of its effect.
    pub fn find(places: &HashMap<ItemId, Place>, action: ItemId) -> Option<(usize, Self)> {
        let mut place = places.get(&action).filter(|place| place.kind == FxItemKind::Action)?;
        let mut calls = Vec::new();
        loop {
            let parent = places.get(&place.parent?)?;
            let (effect, start) = match parent.kind {
                FxItemKind::Action => {
                    calls.push(place.index);
                    place = parent;
                    continue;
                }
                FxItemKind::State => {
                    let effect = places.get(&parent.parent?)?.index;
                    (effect, Start::Action { state: parent.index, action: place.index })
                }
                _ => (parent.index, Start::Effect(place.index)),
            };
            calls.reverse();
            return Some((effect, Self { start, calls }));
        }
    }

    pub fn follow<'a>(&self, effect: &'a Effect, ids: &'a EffectIds) -> Option<(Call<'a>, &'a ActionIds)> {
        let start = match self.start {
            Start::Effect(0) => (Call { kind: ListKind::Effect(1), list: &effect.param_list1 }, &ids.lists[0]),
            Start::Effect(_) => (Call { kind: ListKind::Effect(2), list: &effect.param_list2 }, &ids.lists[1]),
            Start::Action { state, action } => {
                let Action { id, param_list, .. } = effect.state_map.states.get(state)?.actions.get(action)?;
                let ids = ids.states.get(state)?.actions.get(action)?;
                (Call { kind: ListKind::Action(*id), list: param_list }, ids)
            }
        };
        self.calls.iter().try_fold(start, |(call, ids), &i| {
            Some((Call::in_param(call.list.params.get(i)?)?, ids.calls.get(i)?.as_ref()?))
        })
    }

    pub fn follow_mut<'a>(
        &self,
        effect: &'a mut Effect,
        ids: &'a mut EffectIds,
    ) -> Option<(&'a mut ParamList, &'a mut ActionIds)> {
        let [ids1, ids2] = &mut ids.lists;
        let start = match self.start {
            Start::Effect(0) => (&mut effect.param_list1, ids1),
            Start::Effect(_) => (&mut effect.param_list2, ids2),
            Start::Action { state, action } => {
                let list = &mut effect.state_map.states.get_mut(state)?.actions.get_mut(action)?.param_list;
                (list, ids.states.get_mut(state)?.actions.get_mut(action)?)
            }
        };
        self.calls.iter().try_fold(start, |(list, ids), &i| {
            Some((called_list_mut(list.params.get_mut(i)?)?, ids.calls.get_mut(i)?.as_mut()?))
        })
    }
}
