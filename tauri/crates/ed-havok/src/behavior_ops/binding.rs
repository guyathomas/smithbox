use sb_contract::Result;
use sb_havok::reflection::{ArrayShape, IntStorage, Type, TypeKind};

use super::edit::Operation;
use super::variables::VariableType;
use crate::behavior_core::{same, Behavior};
use crate::doc_model::{class_of, Place};

/// What no variable should drive.
const NOT_BINDABLE: [&str; 4] = ["userData", "variableBindingSet", "propertyBag", "name"];

/// A field that a variable can drive: a number, a flag, a vector or a quaternion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BindableMember {
    /// As the bindings write it, without `m_`.
    pub name: &'static str,
    ty: Type<'static>,
}

impl BindableMember {
    fn is_bindable(&self) -> bool {
        let is_vector = || matches!(self.ty.array_shape(), ArrayShape::Vector4 | ArrayShape::Quaternion);
        !NOT_BINDABLE.contains(&self.name)
            && match self.ty.kind() {
                TypeKind::Bool | TypeKind::Int | TypeKind::Float => true,
                TypeKind::Array => is_vector(),
                _ => false,
            }
    }

    /// What C# calls its type: `Single`, or the name of an enum.
    pub fn type_name(&self) -> &'static str {
        // `hkEnum<hkbClipGenerator::PlaybackMode, hkInt8>`. Not every game's types tell the values of an enum
        let identity = &*self.ty.data().identity;
        let of = identity.split_once('<').and_then(|(_, of)| of.split(',').next()).unwrap_or(identity);
        match self.ty.kind() {
            TypeKind::Bool => "Boolean",
            TypeKind::Float if self.ty.is_double() => "Double",
            TypeKind::Float => "Single",
            TypeKind::Array if self.ty.array_shape() == ArrayShape::Quaternion => "Quaternion",
            TypeKind::Array => "Vector4",
            _ => match (of.rsplit_once("::"), self.ty.int_storage()) {
                (Some((_, name)), _) => name,
                (None, IntStorage::I8) => "SByte",
                (None, IntStorage::U8) => "Byte",
                (None, IntStorage::I16) => "Int16",
                (None, IntStorage::U16) => "UInt16",
                (None, IntStorage::I32) => "Int32",
                (None, IntStorage::U32) => "UInt32",
                (None, IntStorage::I64) => "Int64",
                (None, IntStorage::U64) => "UInt64",
            },
        }
    }

    /// Whether variables of a type are meant for it (`IsSuitableVariableType`). Another can be bound too, but may do nothing.
    pub fn suits(&self, variable: VariableType) -> bool {
        match self.ty.kind() {
            TypeKind::Float => variable == VariableType::Real,
            TypeKind::Array if self.ty.array_shape() == ArrayShape::Quaternion => variable == VariableType::Quaternion,
            TypeKind::Array => matches!(variable, VariableType::Vector3 | VariableType::Vector4),
            _ => variable.is_word() && variable != VariableType::Real,
        }
    }
}

impl<'a> Behavior<'a> {
    /// Whether an object can have bindings.
    pub fn is_bindable(&self, object: &Place) -> bool {
        self.record(object).is_some_and(|record| record.get("variableBindingSet").is_some())
    }

    /// The fields of an object itself that a variable can drive. C# also gives those that only other games' files have.
    pub fn bindable_members(&self, object: &Place) -> impl Iterator<Item = BindableMember> {
        let class = self.record(object).map(|record| class_of(record.ty()));
        let members = class.into_iter().flat_map(|class| {
            let fields = class.fields.iter().map(|field| &class.ty.fields()[*field]);
            fields.map(|field| BindableMember { name: &field.name, ty: class.ty.field_type(field) })
        });
        members.filter(BindableMember::is_bindable)
    }

    /// The bindings of an object.
    pub fn own_bindings(&self, object: &Place) -> impl Iterator<Item = Place> + 'a {
        let set = object.target_in(self.document, "variableBindingSet");
        let bindings = set.map(|set| self.bindings(&set));
        bindings.into_iter().flatten()
    }

    /// The binding of an object to one of its fields.
    pub fn own_binding(&self, object: &Place, member: &BindableMember) -> Option<Place> {
        self.own_bindings(object).find(|binding| same(self.text(binding, "memberPath"), member.name))
    }
}

impl Operation<'_> {
    /// Makes a variable drive a field of an object. A field that is bound already gets the variable instead.
    pub fn bind_variable(&mut self, object: &Place, member: &BindableMember, variable: i32) -> Result<()> {
        if !self.behavior.is_bindable(object) {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_Not_Bindable", &[&self.behavior.label(object)]));
        }
        if self.behavior.variable_name(variable).is_none() {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_No_Variable", &[]));
        }
        if let Some(binding) = self.behavior.own_binding(object, member) {
            self.draft.set_field(&binding, "variableIndex", variable)?;
            return self.draft.set_field(&binding, "bindingType", 0);
        }
        let set = match object.target_in(self.behavior.document, "variableBindingSet") {
            Some(set) => set,
            None => {
                let Some(set) = self.object_for(object, "variableBindingSet") else {
                    return Err(self.refuse("HAVOK_BehaviorActions_Error_Cannot_Create", &[&"hkbVariableBindingSet"]));
                };
                self.draft.set_field(&set.into(), "indexOfBindingToEnable", -1)?;
                self.draft.set_field(object, "variableBindingSet", set)?;
                set.into()
            }
        };
        let new = self.list(&set, "bindings").and_then(|bindings| Some((self.entry_for(&bindings)?, bindings)));
        let Some((mut binding, bindings)) = new else {
            let class = "hkbVariableBindingSet.Binding";
            return Err(self.refuse("HAVOK_BehaviorActions_Error_Cannot_Create", &[&class]));
        };
        binding.set("memberPath", member.name)?;
        binding.set("variableIndex", variable)?;
        // As in every binding of the games
        binding.set("bitIndex", -1)?;
        self.draft.push(&bindings, binding)?;
        Ok(())
    }

    /// Removes some of the bindings of an object. Without any left it has no set of them either, as in the games' files.
    pub fn remove_bindings(&mut self, object: &Place, bindings: &[Place]) -> Result<()> {
        let set = object.target_in(self.behavior.document, "variableBindingSet");
        let is_any = |set: &Place| self.behavior.bindings(set).any(|binding| bindings.contains(&binding));
        match set.filter(is_any) {
            Some(set) => self.remove_from_set(&set, bindings, std::slice::from_ref(object)),
            None => Err(self.refuse("HAVOK_BehaviorActions_Error_Not_Referenced", &[])),
        }
    }

    /// Removes bindings from a set, or the set from its owners when none is left.
    pub(super) fn remove_from_set(&mut self, set: &Place, bindings: &[Place], owners: &[Place]) -> Result<()> {
        let all: Vec<_> = self.behavior.bindings(set).collect();
        if all.iter().all(|binding| bindings.contains(binding)) {
            for owner in owners {
                self.draft.set_field(owner, "variableBindingSet", None::<sb_havok::ObjectId>)?;
            }
            return Ok(());
        }
        for binding in all.iter().filter(|binding| bindings.contains(binding)) {
            self.draft.remove_item(binding)?;
        }
        // The binding of the field that turns the object on, which goes before the others
        let enabling = self.behavior.int(set, "indexOfBindingToEnable");
        if let Some(index) = usize::try_from(enabling).ok().filter(|index| *index < all.len()) {
            let before = all[..index].iter().filter(|binding| !bindings.contains(binding)).count();
            let index = if bindings.contains(&all[index]) { -1 } else { before as i32 };
            if index != enabling {
                self.draft.set_field(set, "indexOfBindingToEnable", index)?;
            }
        }
        Ok(())
    }
}
