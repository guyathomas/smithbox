//! The items as every format has them.

use super::ids::{ActionIds, Call, EffectIds, ListKind, ListPath, StateIds};
use super::walk::{self, Whole};
use super::{exits, values, DlseEffect};
use crate::fx_model::{
    FxAction, FxActionRole, FxItemKind, FxNode, FxNodeKind, FxResourceListKind, FxState, FxTransition, FxVariant,
    ItemId, Place,
};
use sb_fx::ffxdlse::{ActionView, FxEffect as Effect, ResourceSet, State, Trigger};

/// An action, a call or a param list of the effect, with what tells about it.
pub(super) struct Found<'a> {
    pub kind: ListKind,
    pub view: ActionView<'a>,
    pub ids: &'a ActionIds,
}

impl DlseEffect {
    pub(super) fn find_effect(&self, index: usize) -> Option<(Whole<'_>, &EffectIds)> {
        Some((walk::effects(&self.file.effect).into_iter().nth(index)?, self.ids.get(index)?))
    }

    pub(super) fn place_of(&self, id: ItemId, kind: FxItemKind) -> Option<Place> {
        self.place(id).filter(|place| place.kind == kind)
    }

    pub(super) fn find_state(&self, id: ItemId) -> Option<(&State, &StateIds)> {
        let place = self.place_of(id, FxItemKind::State)?;
        let (whole, ids) = self.find_effect(self.place(place.parent?)?.index)?;
        Some((whole.effect.state_map.states.get(place.index)?, ids.states.get(place.index)?))
    }

    pub(super) fn find_exit(&self, id: ItemId) -> Option<&Trigger> {
        let place = self.place_of(id, FxItemKind::Exit)?;
        self.find_state(place.parent?)?.0.triggers.get(place.index)
    }

    pub(super) fn find_action(&self, id: ItemId) -> Option<Found<'_>> {
        let (index, path) = ListPath::find(&self.places, id)?;
        let (Whole { effect, .. }, ids) = self.find_effect(index)?;
        let (Call { kind, list }, ids) = path.follow(effect, ids)?;
        let view = match kind {
            ListKind::Effect(number) => ActionView::for_effect(&self.schema, self.game, effect, number == 2),
            ListKind::Action(action) => ActionView::new(&self.schema, self.game, action, list),
            // No action has this number, since the schema doesn't tell what an effect is called with
            ListKind::EffectCall(_) => ActionView::new(&self.schema, self.game, i32::MIN, list),
        };
        Some(Found { kind, view, ids })
    }

    pub(super) fn describe_variants(&self) -> Vec<FxVariant> {
        if self.file.effect.variants.is_none() {
            return Vec::new();
        }
        let effects = walk::effects(&self.file.effect).into_iter().zip(&self.ids);
        let describe = |(whole, ids): (Whole, &EffectIds)| FxVariant {
            effect_id: whole.effect.id,
            root: Some(ids.root),
            states: describe_states(whole.effect, ids),
        };
        effects.map(describe).collect()
    }

    pub(super) fn describe_first_states(&self) -> Vec<FxState> {
        self.find_effect(0).map_or(Vec::new(), |(whole, ids)| describe_states(whole.effect, ids))
    }

    pub(super) fn describe_state(&self, id: ItemId) -> Option<FxState> {
        let index = self.place_of(id, FxItemKind::State)?.index;
        let (state, ids) = self.find_state(id)?;
        Some(describe_state(index, state, ids))
    }

    pub(super) fn describe_node(&self, id: ItemId) -> Option<FxNode> {
        let (whole, ids) = self.find_effect(self.place_of(id, FxItemKind::Node)?.index)?;
        Some(FxNode {
            id,
            kind: FxNodeKind::Root,
            type_id: 0,
            children: Vec::new(),
            actions: ids.lists.iter().map(|list| list.id).collect(),
            configs: None,
            state_config_map: None,
            target_effect: None,
            states: None,
            resource_lists: describe_resources(&whole.effect.resource_set),
        })
    }

    pub(super) fn describe_action(&self, id: ItemId) -> Option<FxAction> {
        let Found { kind, view, ids } = self.find_action(id)?;
        let (type_id, role) = match kind {
            ListKind::Effect(number) => (-i32::from(number), FxActionRole::EffectParams(number)),
            ListKind::Action(number) | ListKind::EffectCall(number) => (number, FxActionRole::Action),
        };
        // The schema's names for the lists of the effect are only its keys
        let named = view.def.filter(|_| role == FxActionRole::Action);
        let slot = named.map(|def| &def.category).filter(|category| !category.is_empty());
        Some(FxAction {
            id,
            type_id,
            name: named.map(|def| def.name.clone()),
            slot: slot.cloned(),
            is_appearance: slot.is_some_and(|slot| slot == "Appearance"),
            description: view.def.and_then(|def| def.desc.clone()),
            has_layout: view.slots.is_some(),
            is_typed: view.fits(),
            calls: ids.calls.iter().flatten().map(|call| call.id).collect(),
            target_effect: if let ListKind::EffectCall(effect) = kind { Some(effect) } else { None },
            role,
        })
    }

    /// What the texts of the comparison leave out: of an effect in a file with several, what is stored beside it, and
    /// of an action, its list's unknown number and the ints that are shown rounded.
    pub(super) fn describe_details(&self, id: ItemId) -> Vec<(String, String)> {
        if let Some(place) = self.place_of(id, FxItemKind::Node) {
            let variant = self.find_effect(place.index).and_then(|(whole, _)| whole.variant);
            return variant.map(|v| ("Variant".into(), format!("{} {}", v.unk00, v.hash))).into_iter().collect();
        }
        let Some(Found { view, .. }) = self.find_action(id) else { return Vec::new() };
        let mut details = vec![("Header".into(), view.list.unk04.to_string())];
        let exact = view.list.params.iter().enumerate().filter_map(|(i, param)| Some((i, values::exact_ints(param)?)));
        details.extend(exact.map(|(i, ints)| (format!("{i} {}/Exact", view.name_of(i)), ints)));
        details
    }
}

fn describe_states(effect: &Effect, ids: &EffectIds) -> Vec<FxState> {
    let states = effect.state_map.states.iter().zip(&ids.states).enumerate();
    states.map(|(i, (state, ids))| describe_state(i, state, ids)).collect()
}

fn describe_state(index: usize, state: &State, ids: &StateIds) -> FxState {
    FxState {
        id: ids.id,
        index,
        transitions: state.triggers.iter().zip(&ids.exits).map(|(exit, &id)| describe_exit(id, exit)).collect(),
        actions: ids.actions.iter().map(|action| action.id).collect(),
    }
}

pub(super) fn describe_exit(id: ItemId, exit: &Trigger) -> FxTransition {
    FxTransition { id, target_state: exit.state_index, condition: exits::describe(&exit.evaluator), is_editable: true }
}

fn describe_resources(set: &ResourceSet) -> Vec<(FxResourceListKind, Vec<i32>)> {
    vec![
        (FxResourceListKind::Models, set.vector1.clone()),
        (FxResourceListKind::Textures, set.vector2.clone()),
        (FxResourceListKind::Unknown3, set.vector3.clone()),
        (FxResourceListKind::Actions, set.vector4.clone()),
        (FxResourceListKind::Effects, set.vector5.clone()),
    ]
}
