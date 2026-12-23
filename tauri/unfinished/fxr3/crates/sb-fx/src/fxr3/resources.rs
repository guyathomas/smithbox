use super::{Fxr, FxrAction, FxrActionView, FxrCurve, FxrGame, FxrNode, FxrOperand, FxrSchema, FxrValueKind};
use sb_io::Result;
use serde::Serialize;
use std::collections::BTreeSet;

/// The lists in the header of version 5.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FxrReferences {
    pub sfx: Vec<i32>,
    pub external_values1: Vec<i32>,
    pub external_values2: Vec<i32>,
}

/// A texture, model, animation binder or sound that an effect uses.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FxrResource<'a> {
    pub kind: &'a str,
    pub id: i32,
    #[serde(skip)]
    pub action: &'a FxrAction,
    /// The name of the value in the schema.
    pub name: &'a str,
    pub texture_type: Option<&'a str>,
}

impl Fxr {
    /// What the header's lists should have. They are the same in the files of SDT, ER and AC6; a few of NR also have
    /// 10000 in the first list.
    pub fn compute_references(&self) -> FxrReferences {
        let (mut sfx, mut external1, mut external2) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
        for node in self.root.walk() {
            if node.r#type == 2001 {
                let references = node.actions.iter().filter(|action| action.r#type == 132);
                sfx.extend(references.filter_map(|action| action.fields1.first()).map(|&id| id as i32));
            }
            let properties = FxrNode::all_actions(node).flat_map(FxrAction::properties);
            for modifier in properties.flat_map(|property| &property.modifiers) {
                let Some(&value) = modifier.fields.first() else { continue };
                let value = value as i32;
                match modifier.modifier_type() {
                    38 => {
                        external1.insert(value);
                    }
                    39 => {
                        if value != 10000 {
                            external1.insert(value);
                        }
                        external2.insert(value);
                    }
                    _ => (),
                }
            }
        }
        let conditions = self.states.iter().flat_map(|state| &state.conditions);
        let operands = conditions.flat_map(|condition| [&condition.left, &condition.right]);
        external1.extend(operands.filter(|o| o.r#type == -3 && o.has_value).map(FxrOperand::int_value));
        FxrReferences {
            sfx: sfx.into_iter().collect(),
            external_values1: external1.into_iter().collect(),
            external_values2: external2.into_iter().collect(),
        }
    }

    /// Updates the header's lists. To be called after edits.
    pub fn rebuild_references(&mut self) {
        let references = self.compute_references();
        self.sfx_references = references.sfx;
        self.external_values1 = references.external_values1;
        self.external_values2 = references.external_values2;
    }

    /// The resources of the actions that the schema knows. Those of properties only count if they are constant.
    pub fn resources<'a>(&'a self, schema: &'a FxrSchema, game: FxrGame) -> Result<Vec<FxrResource<'a>>> {
        let mut resources = Vec::new();
        for action in self.all_actions() {
            let view = FxrActionView::new(schema, action, game);
            if !view.is_typed() {
                continue;
            }
            for name in view.names() {
                let Some(def) = view.describe(name) else { continue };
                let Some(kind) = def.resource.as_deref().filter(|_| view.is_stored(name)) else { continue };
                let id = match view.kind_of(name) {
                    FxrValueKind::Field => view.get_int(name)?,
                    FxrValueKind::Property => {
                        let Some(property) = view.get_property(name)? else { continue };
                        let Some(constant) = FxrCurve::decode(property)?.constant else { continue };
                        constant.first().map_or(0, |&value| f64::from(value).round_ties_even() as i32)
                    }
                    _ => continue,
                };
                resources.push(FxrResource { kind, id, action, name, texture_type: def.texture_type.as_deref() });
            }
        }
        Ok(resources)
    }
}
