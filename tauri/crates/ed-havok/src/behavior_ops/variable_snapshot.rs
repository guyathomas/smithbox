use std::sync::Arc;

use sb_contract::Result;
use sb_havok::{HavokDocument, HavokProfile, Record, Value};

use super::cross_file::detached;
use super::edit::Operation;
use super::paste::unique_name;
use crate::behavior_core::{for_registry, int, Behavior, Copier};
use crate::doc_model::IndexRole;

/// A variable as it was when it was copied, for pasting into any file with the same classes (`HavokVariableSnapshot`).
#[derive(Debug, Clone)]
pub struct VariableSnapshot {
    pub name: Arc<str>,
    pub(super) profile: &'static HavokProfile,
    info: Record,
    bounds: Option<Record>,
    value: Record,
    /// A vector, of which `value` is the index.
    vector: Option<Value>,
    /// The object of a pointer, of which `value` is the index.
    object: Option<HavokDocument>,
}

/// The list that has the value of a variable which isn't a number.
fn list_of_values(info: &Record) -> Option<&'static str> {
    match int(info, "type") {
        Some(5) => Some("variantVariableValues"),
        Some(6..=8) => Some("quadVariableValues"),
        _ => None,
    }
}

impl Behavior<'_> {
    /// Copies a variable. `None` when the file doesn't have all of it.
    pub fn snapshot_variable(&self, index: i32) -> Option<VariableSnapshot> {
        let at = usize::try_from(index).ok()?;
        let document = self.document;
        let name = match self.symbols.string_data.field(document, "variableNames")?.item(at).value(document)? {
            Value::String(name) => name.unwrap_or_default(),
            _ => return None,
        };
        let info = self.record(&self.variable_info(index)?)?.clone();
        let value = self.record(&self.variable_value(index)?)?.clone();
        let bounds = self.variable_bounds(index).and_then(|bounds| self.record(&bounds)).cloned();
        let more = list_of_values(&info).and_then(|list| {
            let values = self.symbols.graph_data.as_ref()?.target_in(document, "variableInitialValues")?;
            Some(values.field(document, list)?.item(usize::try_from(int(&value, "value")?).ok()?))
        });
        let vector = more.as_ref().and_then(|more| more.value(document)).filter(|v| matches!(v, Value::Vector4(_)));
        let object = more.and_then(|more| detached(document, &more.target(document)?).ok());
        Some(VariableSnapshot { name, profile: document.profile, info, bounds, value, vector, object })
    }
}

impl Operation<'_> {
    /// Adds a copied variable at the end, with a name of its own when there is one with this name. Gives its number.
    pub fn paste_variable(&mut self, variable: &VariableSnapshot) -> Result<i32> {
        let document = self.behavior.document;
        let missing = || self.refuse("HAVOK_BehaviorActions_Error_No_Graph_Data", &[]);
        let data = self.behavior.symbols.graph_data.clone().ok_or_else(missing)?;
        let values = data.target_in(document, "variableInitialValues").ok_or_else(missing)?;
        let names = self.list(&self.behavior.symbols.string_data, "variableNames").ok_or_else(missing)?;
        let infos = self.list(&data, "variableInfos").ok_or_else(missing)?;
        let words = self.list(&values, "wordVariableValues").ok_or_else(missing)?;
        let more =
            list_of_values(&variable.info).map(|list| self.list(&values, list).ok_or_else(missing)).transpose()?;
        if variable.profile.sdk != document.profile.sdk {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_Paste_Version", &[]));
        }

        let ours = |record: &Record| for_registry(record, variable.profile.registry(), document.profile.registry());
        let (info, mut value) = (ours(&variable.info)?, ours(&variable.value)?);
        if let Some(more) = more {
            let new = match (&variable.vector, &variable.object) {
                (Some(vector), _) => vector.clone(),
                (None, Some(object)) => {
                    Copier::to_other_file(object, |_| None).copy(&mut self.draft, &object.root.into())?
                }
                (None, None) => Value::default_of(more.item(0).ty(document).ok_or_else(missing)?),
            };
            value.set("value", self.draft.push(&more, new)? as i64)?;
        }
        let known = self.behavior.names(IndexRole::Variable).map(|names| names.iter().collect()).unwrap_or_default();
        let index = self.draft.push(&names, unique_name(&known, variable.name.clone()))?;
        self.draft.push(&infos, info)?;
        self.draft.push(&words, value)?;
        // Each variable has bounds, or none has
        if let Some(bounds) = self.list(&data, "variableBounds").filter(|list| self.draft.len(list) == Ok(index)) {
            let new = match &variable.bounds {
                Some(bounds) => Some(ours(bounds)?),
                None => self.entry_for(&bounds),
            };
            if let Some(new) = new {
                self.draft.push(&bounds, new)?;
            }
        }
        Ok(index as i32)
    }
}
