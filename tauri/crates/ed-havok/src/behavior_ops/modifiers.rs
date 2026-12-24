use std::collections::HashSet;
use std::sync::Arc;

use sb_contract::Result;
use sb_havok::Value;

use super::edit::Operation;
use super::variables::unique_name;
use crate::behavior_core::{Behavior, Copier};
use crate::doc_model::{gone, Place};

/// What has a modifier: lists of them (`hkbModifierList`), or an `hkbModifierGenerator` itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModifierHolders {
    pub lists: Vec<Place>,
    pub generator: Option<Place>,
}

impl Behavior<'_> {
    /// Only a modifier in a list can be duplicated, and only one that no generator has can be deleted.
    pub fn modifier_holders(&self, modifier: &Place) -> ModifierHolders {
        let has =
            |parent: &Place| parent.targets_in(self.document, "modifiers").iter().flatten().any(|one| one == modifier);
        let plays = |parent: &Place| parent.target_in(self.document, "modifier").as_ref() == Some(modifier);
        let parents = self.symbols.parents(modifier);
        ModifierHolders {
            lists: parents.clone().filter(|parent| has(parent)).cloned().collect(),
            generator: parents.filter(|parent| plays(parent)).last().cloned(),
        }
    }

    /// The first modifier of each class, in the order of the classes' names: what [`Operation::add_modifier`] can copy.
    pub fn modifier_templates(&self) -> Vec<&Place> {
        let mut seen = HashSet::new();
        let modifiers = self.symbols.modifiers.iter();
        let mut templates: Vec<_> = modifiers.filter(|modifier| seen.insert(self.class_name(modifier))).collect();
        templates.sort_by_key(|modifier| self.class_name(modifier));
        templates
    }

    /// Whether a modifier runs. `None` for one that can't be turned off.
    pub fn is_modifier_enabled(&self, modifier: &Place) -> Option<bool> {
        self.record(modifier)?.bool("enable").ok()
    }
}

impl Operation<'_> {
    /// Copies a modifier to the place after it in the first list that has it. Gives the copy.
    pub fn duplicate_modifier(&mut self, modifier: &Place) -> Result<Place> {
        let holders = self.behavior.modifier_holders(modifier);
        let Some(holder) = holders.lists.first() else {
            return Err(self.refuse("HAVOK_Modifiers_Error_Not_In_List", &[]));
        };
        let list = self.list(holder, "modifiers").ok_or_else(gone)?;
        let mut entries = holder.targets_in(self.behavior.document, "modifiers").into_iter();
        let index = entries.position(|entry| entry.as_ref() == Some(modifier)).ok_or_else(gone)?;
        let (new, copy) = self.copy_modifier(modifier, "")?;
        self.draft.insert(&list, index + 1, copy)?;
        Ok(new)
    }

    /// Adds a copy of a modifier at the end of a list, so that the new one has settings that the game uses. Gives the copy.
    pub fn add_modifier(&mut self, modifier_list: &Place, template: &Place) -> Result<Place> {
        let Some(list) = self.list(modifier_list, "modifiers") else {
            return Err(self.refuse("HAVOK_Modifiers_Error_Not_In_List", &[]));
        };
        let (new, copy) = self.copy_modifier(template, self.behavior.class_name(template))?;
        self.draft.push(&list, copy)?;
        Ok(new)
    }

    /// Makes a copy with a name that no other modifier of the class has, and gives it with what to put into a list.
    fn copy_modifier(&mut self, modifier: &Place, otherwise: &str) -> Result<(Place, Value)> {
        let behavior = self.behavior;
        let class = behavior.class_name(modifier);
        let others = behavior.symbols.objects().iter().filter(|object| behavior.class_name(object) == class);
        let used: HashSet<_> = others.map(|object| behavior.text(object, "name")).collect();
        let name = match behavior.record(modifier).ok_or_else(gone)?.get("name") {
            Some(Value::String(Some(name))) => name.clone(),
            _ => Arc::from(otherwise),
        };
        let mut copier = Copier::new(behavior, true);
        let copy = copier.copy(&mut self.draft, modifier)?;
        let new = copier.copy_of(modifier).ok_or_else(gone)?;
        self.draft.set_field(&new, "name", unique_name(&name, |name| used.contains(name)))?;
        Ok((new, copy))
    }

    /// Takes a modifier out of every list that has it.
    pub fn delete_modifier(&mut self, modifier: &Place) -> Result<()> {
        let ModifierHolders { lists, generator } = self.behavior.modifier_holders(modifier);
        if let Some(generator) = generator {
            let generator = self.behavior.outline_label(&generator);
            return Err(self.refuse("HAVOK_Modifiers_Error_Generator_Holds", &[&generator]));
        }
        if lists.is_empty() {
            return Err(self.refuse("HAVOK_Modifiers_Error_Not_In_List", &[]));
        }
        lists.iter().try_for_each(|list| self.remove_all(list, "modifiers", modifier))
    }
}
