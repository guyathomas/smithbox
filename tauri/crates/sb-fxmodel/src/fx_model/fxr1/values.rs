//! The values of an action: the nodes of its container, or the fields of a record.

use super::describe::NodeAction;
use super::index::Item;
use super::records::{self, RecordValue};
use super::stored::Stored;
use super::Fxr1Effect;
use crate::fx_model::effect::{no_such_item, no_such_value};
use crate::fx_model::{FxContent, FxEnumMember, FxFileType, FxValue, ItemId, ValuePath};
use sb_fx::ffxdlse::{EnumMemberDef, ParamDef};
use sb_fx::fxr1::{ContainerId, Fxr1, Node, NodeId};
use sb_fx::fxr3::FxrCurve;
use sb_io::{Error, Result};

/// How many wrappers there can be around a value. More are only in a damaged file, where one can be in itself.
const MAX_WRAPPERS: usize = 32;

/// The nodes of a container. None of them is there if it isn't.
pub(super) fn nodes_of(file: &Fxr1, container: Option<ContainerId>) -> &[Option<NodeId>] {
    container.and_then(|id| file.containers.get(id)).map_or(&[], |container| &container.nodes)
}

/// The node that a wrapper is around, or that another one in it is. Any other node is itself.
pub(super) fn unwrapped(file: &Fxr1, mut id: NodeId) -> Option<NodeId> {
    for _ in 0..=MAX_WRAPPERS {
        match file.nodes.get(id)? {
            Node::FloatWrapNode82 { node, .. } | Node::ColorWrapNode84 { node, .. } => id = (*node)?,
            _ => return Some(id),
        }
    }
    None
}

impl Fxr1Effect {
    pub(super) fn describe_values(&self, action: ItemId) -> Option<Vec<FxValue>> {
        if let Some(values) = self.describe_record(action) {
            return Some(values);
        }
        let action = self.node_action(self.index.item(action)?)?;
        Some((0..nodes_of(&self.file, action.container).len()).map(|i| self.describe_node_value(&action, i)).collect())
    }

    pub(super) fn describe_value(&self, action: ItemId, index: usize) -> Option<FxValue> {
        if let Some(values) = self.describe_record(action) {
            return values.into_iter().nth(index);
        }
        let action = self.node_action(self.index.item(action)?)?;
        (index < nodes_of(&self.file, action.container).len()).then(|| self.describe_node_value(&action, index))
    }

    /// None if it isn't a record.
    fn describe_record(&self, action: ItemId) -> Option<Vec<FxValue>> {
        // Values are found by changeable references, so a copy is made to read them
        Some(match self.index.item(action)? {
            Item::Data(id) => {
                let mut data = self.file.action_data.get(id)?.clone();
                records::data_values(&mut data, self.file.wide).into_iter().map(describe_field).collect()
            }
            Item::Modifier(id) => {
                let mut modifier = self.file.modifiers.get(id)?.clone();
                records::modifier_values(&mut modifier).into_iter().map(describe_field).collect()
            }
            _ => return None,
        })
    }

    fn describe_node_value(&self, action: &NodeAction, index: usize) -> FxValue {
        let node = nodes_of(&self.file, action.container).get(index).copied().flatten();
        self.describe_stored(node, action.param_def(index), &action.name_of(index), 0)
    }

    fn describe_stored(&self, id: Option<NodeId>, def: Option<&ParamDef>, name: &str, depth: usize) -> FxValue {
        let mut node = id.and_then(|id| self.file.nodes.get(id)).cloned();
        let type_id = node.as_ref().map(Node::type_id);
        let is_texture = matches!(node, Some(Node::TextureNode40 { .. }));
        let is_constant_color = matches!(node, Some(Node::ColorNode15 { .. }));
        let stored = node.as_mut().map_or(Stored::Other, Stored::of_node);

        let enumeration = def.and_then(|def| self.schema.enums.get_key_value(def.enum_name.as_ref()?));
        let member = |member: &EnumMemberDef| FxEnumMember {
            name: member.name.clone(),
            value: member.value,
            description: member.desc.clone(),
        };
        let value = FxValue {
            is_unknown: name.starts_with("unk") || name.starts_with("param"),
            is_stored: type_id.is_some(),
            description: def.and_then(|def| def.desc.clone()),
            enum_name: enumeration.map(|(name, _)| name.clone()),
            enum_members: enumeration.iter().flat_map(|(_, def)| &def.members).map(member).collect(),
            resource: is_texture.then(|| "texture".into()),
            is_color: is_constant_color || matches!(&stored, Stored::Sequence(sequence) if sequence.is_color()),
            file_type: type_id.map(|id| FxFileType {
                id,
                name: self.schema.value_type(id, self.game).and_then(|def| def.name.clone()),
            }),
            ..plain_value(name.into(), &stored)
        };
        let content = match stored {
            Stored::Wrapper { inner: Some(_), .. } if depth == MAX_WRAPPERS => {
                FxContent::Unreadable("There are too many values in each other".into())
            }
            Stored::Wrapper { inner: Some(inner), factor } => {
                FxContent::Wrapped { inner: Box::new(self.describe_stored(Some(inner), def, name, depth + 1)), factor }
            }
            Stored::Other => {
                let call = id.and_then(|id| self.index.id(Item::Call(id)));
                call.map_or(FxContent::Nothing, FxContent::Call)
            }
            stored => stored.content(),
        };
        FxValue { content, ..value }
    }

    /// A value as it is in the file, to change it.
    fn stored_mut(&mut self, action: ItemId, path: ValuePath) -> Result<Stored<'_>> {
        let item = self.index.item(action).ok_or_else(no_such_item)?;
        let is_wide = self.file.wide;
        let values = match item {
            Item::Data(id) => self.file.action_data.get_mut(id).map(|data| records::data_values(data, is_wide)),
            Item::Modifier(id) => self.file.modifiers.get_mut(id).map(records::modifier_values),
            _ if path.inner > MAX_WRAPPERS => return Err(no_such_value()),
            _ => {
                let container = self.node_action(item).ok_or_else(no_such_item)?.container;
                let node = nodes_of(&self.file, container).get(path.index).copied().flatten();
                let node = (0..path.inner).try_fold(node, |node, _| match self.file.nodes.get(node?)? {
                    Node::FloatWrapNode82 { node, .. } | Node::ColorWrapNode84 { node, .. } => Some(*node),
                    _ => None,
                });
                let node = node.flatten().and_then(|id| self.file.nodes.get_mut(id));
                return node.map(Stored::of_node).ok_or_else(no_such_value);
            }
        };
        let value = values.ok_or_else(no_such_item)?.into_iter().nth(path.index);
        value.filter(|_| path.inner == 0).map(|value| value.stored).ok_or_else(no_such_value)
    }

    pub(super) fn change_numbers(&mut self, action: ItemId, path: ValuePath, shown: &[f64]) -> Result<()> {
        let Stored::Numbers(_, numbers) = self.stored_mut(action, path)? else { return Err(no_such_value()) };
        if numbers.len() != shown.len() {
            return Err(Error::invalid_operation(format!("The value has {} numbers", numbers.len())));
        }
        numbers.into_iter().zip(shown).for_each(|(number, &shown)| number.set(shown));
        Ok(())
    }

    pub(super) fn change_curve(&mut self, action: ItemId, path: ValuePath, shown: &FxrCurve) -> Result<()> {
        let Stored::Sequence(sequence) = self.stored_mut(action, path)? else { return Err(no_such_value()) };
        sequence.set(shown)
    }

    pub(super) fn change_list(&mut self, action: ItemId, path: ValuePath, list: &[i32]) -> Result<()> {
        let Stored::List(values) = self.stored_mut(action, path)? else { return Err(no_such_value()) };
        *values = list.to_vec();
        Ok(())
    }
}

/// A value of which nothing more is known than how it is stored.
fn plain_value(name: String, stored: &Stored) -> FxValue {
    FxValue {
        name,
        kind: stored.kind(),
        components: stored.components(),
        is_unknown: false,
        is_stored: true,
        description: None,
        enum_name: None,
        enum_members: Vec::new(),
        resource: None,
        texture_type: None,
        argument: None,
        is_converted: false,
        is_color: false,
        file_type: None,
        content: FxContent::Nothing,
    }
}

fn describe_field(value: RecordValue) -> FxValue {
    let RecordValue { name, field_type, stored } = value;
    let lower = name.to_lowercase();
    let resource = match lower.as_str() {
        "modelid" => Some("model"),
        _ if lower.starts_with("textureid") => Some("texture"),
        _ => None,
    };
    let value = FxValue {
        is_unknown: name.contains("Unk"),
        resource: resource.map(String::from),
        file_type: Some(FxFileType {
            id: field_type.unwrap_or(-1),
            name: field_type.map(|number| format!("FXField {number}")),
        }),
        ..plain_value(name, &stored)
    };
    FxValue { content: stored.content(), ..value }
}
