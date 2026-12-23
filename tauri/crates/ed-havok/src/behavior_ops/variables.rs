use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use sb_contract::Result;
use sb_havok::profile::HavokSdk;
use sb_havok::reflection::Type;
use sb_havok::{ObjectId, Record, Value};
use sb_io::Vector4;

use super::edit::{is_blank, Operation};
use crate::behavior_core::Behavior;
use crate::doc_model::{IndexRole, Place};

/// What kind a variable is of (`hkbVariableInfo::VariableType`). It is written as C# and Havok write it: `VARIABLE_TYPE_REAL`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VariableType {
    Bool,
    Int8,
    Int16,
    Int32,
    Real,
    Pointer,
    Vector3,
    Vector4,
    Quaternion,
    /// None of them, such as the -1 of an invalid variable.
    Other(i32),
}

impl VariableType {
    /// Those that a variable can have, by their numbers.
    pub const ALL: [Self; 9] = [
        Self::Bool,
        Self::Int8,
        Self::Int16,
        Self::Int32,
        Self::Real,
        Self::Pointer,
        Self::Vector3,
        Self::Vector4,
        Self::Quaternion,
    ];

    fn from_number(number: i32) -> Self {
        let known = usize::try_from(number).ok().and_then(|number| Self::ALL.get(number));
        known.copied().unwrap_or(Self::Other(number))
    }

    fn number(self) -> i32 {
        match self {
            Self::Other(number) => number,
            known => Self::ALL.iter().position(|ty| *ty == known).map_or(-1, |number| number as i32),
        }
    }

    /// Whether a variable has its value itself, so that a new one can be given one.
    pub fn is_word(self) -> bool {
        matches!(self, Self::Bool | Self::Int8 | Self::Int16 | Self::Int32 | Self::Real)
    }

    /// For the types whose variables have an index of their value instead: the list that it is in, and what is put there for a
    /// new variable.
    pub(super) fn value_list(self) -> Option<(&'static str, Value)> {
        let zero = Vector4::default();
        match self {
            Self::Pointer => Some(("variantVariableValues", Value::Pointer(None))),
            Self::Vector3 | Self::Vector4 => Some(("quadVariableValues", zero.into())),
            Self::Quaternion => Some(("quadVariableValues", Vector4 { w: 1.0, ..zero }.into())),
            _ => None,
        }
    }
}

impl fmt::Display for VariableType {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::Bool => "VARIABLE_TYPE_BOOL",
            Self::Int8 => "VARIABLE_TYPE_INT8",
            Self::Int16 => "VARIABLE_TYPE_INT16",
            Self::Int32 => "VARIABLE_TYPE_INT32",
            Self::Real => "VARIABLE_TYPE_REAL",
            Self::Pointer => "VARIABLE_TYPE_POINTER",
            Self::Vector3 => "VARIABLE_TYPE_VECTOR3",
            Self::Vector4 => "VARIABLE_TYPE_VECTOR4",
            Self::Quaternion => "VARIABLE_TYPE_QUATERNION",
            Self::Other(-1) => "VARIABLE_TYPE_INVALID",
            Self::Other(number) => return number.fmt(f),
        })
    }
}

/// A variable with its data, to paste into any file of the same version of Havok (`HavokVariableSnapshot`). It has nothing of the
/// file that it was made of.
#[derive(Debug, Clone, PartialEq)]
pub struct VariableSnapshot {
    pub name: Arc<str>,
    pub ty: VariableType,
    sdk: HavokSdk,
    parts: Parts,
    /// What a pointer leads to, itself first. They refer to each other by their index here.
    objects: Vec<Record>,
}

/// What a file has for a variable, but for its name.
#[derive(Debug, Clone, PartialEq)]
struct Parts {
    info: Record,
    /// Its value, or the index of that.
    word: Record,
    bounds: Option<Record>,
    /// The value that is in a list. `None` when the index is wrong too.
    value: Option<Value>,
}

/// The lists that have an entry for each variable.
pub(super) struct VariableLists {
    pub names: Place,
    pub infos: Place,
    pub words: Place,
    /// Has one for each variable, or none at all.
    pub bounds: Option<Place>,
    /// The `hkbVariableValueSet`, which has the words and the lists of other values.
    pub values: Place,
}

impl Behavior<'_> {
    /// The number of the first variable with this name.
    pub fn find_variable(&self, name: &str) -> Option<i32> {
        self.names(IndexRole::Variable)?.index_of(name, 0)
    }

    /// `None` when there is no such variable.
    pub fn variable_type(&self, index: i32) -> Option<VariableType> {
        self.variable_info(index).map(|info| VariableType::from_number(self.int(&info, "type")))
    }

    /// Copies a variable (`SnapshotVariable`). `None` when there is no such variable.
    pub fn snapshot_variable(&self, index: i32) -> Option<VariableSnapshot> {
        let names = self.symbols.string_data.field(self.document, "variableNames")?;
        let name = match names.item(usize::try_from(index).ok()?).value(self.document)? {
            Value::String(Some(name)) => name,
            _ => "".into(),
        };
        let mut parts = self.variable_parts(index)?;
        let objects = match &mut parts.value {
            Some(Value::Pointer(Some(object))) => self.with_all_below(std::mem::replace(object, ObjectId(0))),
            _ => Vec::new(),
        };
        Some(VariableSnapshot { name, ty: self.variable_type(index)?, sdk: self.document.profile.sdk, parts, objects })
    }

    /// The value of a vector, quaternion or pointer variable, in the list that such values are in. `None` for other variables.
    pub fn listed_value(&self, index: i32) -> Option<Place> {
        let (list, _) = self.variable_type(index)?.value_list()?;
        let word = self.variable_value(index)?;
        let list = Place::from(word.object).field(self.document, list)?;
        let value = list.item(usize::try_from(self.int(&word, "value")).ok()?);
        value.exists(self.document).then_some(value)
    }

    fn variable_parts(&self, index: i32) -> Option<Parts> {
        let copy = |place: Option<Place>| self.record(&place?).cloned();
        Some(Parts {
            info: copy(self.variable_info(index))?,
            word: copy(self.variable_value(index))?,
            bounds: copy(self.variable_bounds(index)),
            value: self.listed_value(index).and_then(|value| value.value(self.document)),
        })
    }

    /// Copies of an object and all that it leads to, which refer to each other by their index.
    fn with_all_below(&self, object: ObjectId) -> Vec<Record> {
        let (mut found, mut numbers) = (vec![object], HashMap::from([(object, ObjectId(0))]));
        let mut copies = Vec::new();
        while let Some(mut copy) = found.get(copies.len()).and_then(|id| self.document.objects.get(*id)).cloned() {
            copy.visit_pointers_mut(&mut |pointer| {
                if let Some(id) = pointer {
                    *id = *numbers.entry(*id).or_insert_with_key(|id| {
                        found.push(*id);
                        ObjectId(found.len() as u32 - 1)
                    });
                }
            });
            copies.push(copy);
        }
        copies
    }
}

impl Operation<'_> {
    /// Refuses when the file has none.
    pub(super) fn variable_lists(&self) -> Result<VariableLists> {
        let lists = || {
            let data = self.behavior.symbols.graph_data.as_ref()?;
            let values = data.target_in(self.behavior.document, "variableInitialValues")?;
            Some(VariableLists {
                names: self.list(&self.behavior.symbols.string_data, "variableNames")?,
                infos: self.list(data, "variableInfos")?,
                words: self.list(&values, "wordVariableValues")?,
                bounds: self.list(data, "variableBounds"),
                values,
            })
        };
        lists().ok_or_else(|| self.no_graph_data())
    }

    pub(super) fn no_graph_data(&self) -> sb_contract::AppError {
        self.refuse("HAVOK_BehaviorActions_Error_No_Graph_Data", &[])
    }

    fn check_variable_name(&self, name: &str) -> Result<()> {
        match self.behavior.find_variable(name) {
            Some(_) => Err(self.refuse("HAVOK_BehaviorActions_Error_Variable_Exists", &[&name])),
            None => Ok(()),
        }
    }

    /// Adds a variable. The initial value is only for a [word](VariableType::is_word): a vector and a pointer are zero, and a
    /// quaternion turns nothing. Gives its number.
    pub fn add_variable(&mut self, name: &str, ty: VariableType, initial: f64) -> Result<i32> {
        if is_blank(name) {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_No_Name", &[]));
        }
        let lists = self.variable_lists()?;
        self.check_variable_name(name)?;
        let (Some(mut info), Some(mut word)) = (self.entry_for(&lists.infos), self.entry_for(&lists.words)) else {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_Cannot_Create", &[&"hkbVariableInfo"]));
        };
        info.set("type", ty.number())?;
        let bits = if ty == VariableType::Real { (initial as f32).to_bits() as i32 } else { initial as i32 };
        word.set("value", bits)?;
        self.insert_variable(&lists, name, ty, Parts { info, word, bounds: None, value: None })
    }

    /// Copies a variable to the end of the list, without its bindings. One with a pointer shares the object. Gives its number.
    pub fn duplicate_variable(&mut self, index: i32, name: &str) -> Result<i32> {
        if is_blank(name) {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_No_Name", &[]));
        }
        let lists = self.variable_lists()?;
        let is_there = self.behavior.variable_name(index).is_some();
        let variable = self.behavior.variable_type(index).zip(self.behavior.variable_parts(index));
        let (ty, parts) = variable.filter(|_| is_there).ok_or_else(|| self.no_graph_data())?;
        self.check_variable_name(name)?;
        if ty.value_list().is_some() && parts.value.is_none() {
            return Err(self.no_graph_data());
        }
        self.insert_variable(&lists, name, ty, parts)
    }

    /// Adds a copied variable, as `name_Copy` when there is one with its name. A pointer gets an object of its own. Gives its
    /// number.
    pub fn paste_variable(&mut self, variable: &VariableSnapshot) -> Result<i32> {
        let lists = self.variable_lists()?;
        if variable.sdk != self.behavior.document.profile.sdk || !self.can_have(&variable.objects) {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_Paste_Version", &[]));
        }
        let mut parts = variable.parts.clone();
        let copies: Vec<_> = variable.objects.iter().map(|object| self.draft.add(object.clone())).collect();
        let lead = |id: &mut ObjectId| *id = copies.get(id.0 as usize).copied().unwrap_or(*id);
        for copy in &copies {
            if let Some(copy) = self.draft.new_mut(&(*copy).into()) {
                copy.visit_pointers_mut(&mut |pointer| pointer.iter_mut().for_each(lead));
            }
        }
        if let Some(Value::Pointer(pointer)) = &mut parts.value {
            pointer.iter_mut().for_each(lead);
        }
        let name = unique_name(&variable.name, |name| self.behavior.find_variable(name).is_some());
        self.insert_variable(&lists, name, variable.ty, parts)
    }

    /// Whether the classes of some objects are the same in this file. Games with one version of Havok can have fields of their own.
    fn can_have(&self, objects: &[Record]) -> bool {
        let registry = self.behavior.document.objects.registry();
        let names = |ty: Type<'static>| ty.fields().iter().map(|field| &field.name);
        let mut is_same = true;
        for object in objects {
            object.visit(&mut |record| {
                let ty = registry.get(&record.ty().identity);
                is_same &= ty.is_some_and(|ty| names(ty).eq(names(record.ty())));
            });
        }
        is_same
    }

    fn insert_variable(
        &mut self,
        lists: &VariableLists,
        name: impl Into<Value>,
        ty: VariableType,
        parts: Parts,
    ) -> Result<i32> {
        let Parts { info, mut word, bounds, value } = parts;
        if let Some((list, new)) = ty.value_list() {
            let values = self.list(&lists.values, list).ok_or_else(|| self.no_graph_data())?;
            let index = self.draft.push(&values, value.unwrap_or(new))?;
            word.set("value", index as i64)?;
        }
        let count = self.draft.len(&lists.names)?;
        if let Some(list) = &lists.bounds {
            let bounds = bounds.or_else(|| self.entry_for(list));
            if let (Some(bounds), true) = (bounds, self.draft.len(list)? == count) {
                self.draft.push(list, bounds)?;
            }
        }
        self.draft.push(&lists.names, name)?;
        self.draft.push(&lists.infos, info)?;
        self.draft.push(&lists.words, word)?;
        Ok(count as i32)
    }
}

/// A name that isn't used: the same, or else `name_Copy`, `name_Copy2` and so on.
pub(super) fn unique_name(name: &Arc<str>, is_used: impl Fn(&str) -> bool) -> Arc<str> {
    if !is_used(name) {
        return name.clone();
    }
    let others = (2..).map(|number| format!("{name}_Copy{number}"));
    let mut names = std::iter::once(format!("{name}_Copy")).chain(others);
    names.find(|name| !is_used(name)).unwrap_or_default().into()
}
