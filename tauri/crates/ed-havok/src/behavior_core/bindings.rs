use sb_havok::{Items, Value};
use sb_settings::Localization;

use super::symbols::Behavior;
use crate::doc_model::{class_of, item, Place, Step};

/// How many objects up from a field the one that has the bindings is looked for. The paths of Elden Ring and Dark Souls 3 have
/// three parts at most: `hands:0/controlData/targetHandle`.
const MAX_DEPTH: usize = 4;

/// Why the path of a binding leads to no field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathProblem {
    NoField { field: String, class: String },
    NotList { field: String },
    PastEnd { field: String, index: i32, count: usize },
    Null { part: String },
}

impl PathProblem {
    pub fn text(&self, words: &Localization) -> String {
        match self {
            Self::NoField { field, class } => words.format("HAVOK_Validator_Binding_Path_No_Field", &[field, class]),
            Self::NotList { field } => words.format("HAVOK_Validator_Binding_Path_Not_List", &[field]),
            Self::PastEnd { field, index, count } => {
                words.format("HAVOK_Validator_Binding_Path_Past_End", &[field, index, count])
            }
            Self::Null { part } => words.format("HAVOK_Validator_Binding_Path_Null", &[part]),
        }
    }
}

fn bare(field: &str) -> &str {
    field.strip_prefix("m_").unwrap_or(field)
}

/// As `OrdinalIgnoreCase` of .NET.
pub(crate) fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || !a.is_ascii() && !b.is_ascii() && a.to_uppercase() == b.to_uppercase()
}

impl<'a> Behavior<'a> {
    /// The bindings of an `hkbVariableBindingSet`.
    pub fn bindings(&self, set: &Place) -> impl Iterator<Item = Place> + 'a {
        set.targets_in(self.document, "bindings").into_iter().flatten()
    }

    /// Whether a binding is one to a character property and not to a variable.
    pub fn is_character_property(&self, binding: &Place) -> bool {
        self.int(binding, "bindingType") == 1
    }

    /// The binding that gives a field its value.
    ///
    /// A binding names the field by a path from the object that has the binding: the names without `m_`, with the index of an
    /// element. `twistParam:0/onGain` of a `CustomLookAtTwistModifier` is `m_onGain` of its first `TwistParam`.
    pub fn find_binding(&self, object: &Place, field: &str, index: Option<usize>) -> Option<Place> {
        let mut path = bare(field).to_owned();
        if let Some(index) = index {
            path += &format!(":{index}");
        }
        let mut object = object;
        for _ in 0..MAX_DEPTH {
            if let Some(set) = object.target_in(self.document, "variableBindingSet") {
                let is_it = |binding: &Place| same(self.text(binding, "memberPath"), &path);
                if let Some(binding) = self.bindings(&set).find(is_it) {
                    return Some(binding);
                }
            }
            // Only the first one that leads here. What more than one leads to are generators and transition effects, which have
            // bindings of their own
            let parent = self.symbols.parents(object).next()?;
            path = format!("{}/{path}", self.field_of(parent, object)?);
            object = parent;
        }
        None
    }

    /// The part of a path from an object to one that it leads to: `field`, or `field:index` in a list.
    pub fn field_of(&self, parent: &Place, child: &Place) -> Option<String> {
        let class = class_of(self.record(parent)?.ty());
        let name = |field: usize| &*class.ty.fields()[field].name;
        if child.as_object().is_none() {
            return match child.steps().strip_prefix(parent.steps()).filter(|_| child.object == parent.object)? {
                [Step::Field(field)] => Some(name(usize::from(*field)).to_owned()),
                [Step::Field(field), Step::Item(index)] => Some(format!("{}:{index}", name(usize::from(*field)))),
                _ => None,
            };
        }
        let is_child = |value: &Value| *value == Value::Pointer(Some(child.object));
        class.declared.iter().find_map(|field| match self.record(parent)?.get(name(*field))? {
            value if is_child(value) => Some(name(*field).to_owned()),
            Value::Array(array) => match &array.items {
                Items::Values(values) => {
                    values.iter().position(is_child).map(|index| format!("{}:{index}", name(*field)))
                }
                _ => None,
            },
            _ => None,
        })
    }

    /// Follows the path of a binding from the object that has it, and says why it ends at no field.
    pub fn check_path(&self, bindable: &Place, path: &str) -> Result<(), PathProblem> {
        let mut current = self.record(bindable).cloned().map_or(Value::Pointer(None), Value::from);
        let mut parts = path.split('/').peekable();
        while let Some(part) = parts.next() {
            let mut names = part.split(':');
            let (name, index) = (names.next().unwrap_or_default(), names.next());
            let mut value = match &current {
                Value::Record(record) => {
                    let class = class_of(record.ty());
                    let mut fields = class.declared.iter().map(|field| &*class.ty.fields()[*field].name);
                    let field = fields.find(|field| same(field, name));
                    field.and_then(|field| record.get(field)).cloned().ok_or_else(|| class.name.to_string())
                }
                // C# has these as structs with fields of their own
                Value::Vector4(_) | Value::Quaternion(_)
                    if ["x", "y", "z", "w"].iter().any(|axis| same(axis, name)) =>
                {
                    Ok(Value::Float(0.0))
                }
                other => Err(class_of_value(other).to_owned()),
            }
            .map_err(|class| PathProblem::NoField { field: name.to_owned(), class })?;
            if let Some(index) = index {
                let not_list = || PathProblem::NotList { field: name.to_owned() };
                let Value::Array(array) = &value else { return Err(not_list()) };
                let index: i32 = index.trim().parse().map_err(|_| not_list())?;
                let element = usize::try_from(index).ok().and_then(|index| item(&array.items, index));
                let count = array.items.len();
                value = element.ok_or_else(|| PathProblem::PastEnd { field: name.to_owned(), index, count })?;
            }
            if parts.peek().is_none() {
                return Ok(());
            }
            current = match value {
                Value::Pointer(None) | Value::String(None) => return Err(PathProblem::Null { part: part.to_owned() }),
                Value::Pointer(Some(id)) => self.document.objects[id].clone().into(),
                value => value,
            };
        }
        Ok(())
    }

    /// Every binding to a variable, or to a character property, with the object that has it.
    pub fn bindings_to(&self, index: i32, is_character_property: bool) -> Vec<(Place, Place)> {
        let mut found = Vec::new();
        for set in &self.symbols.binding_sets {
            for binding in self.bindings(set) {
                if self.is_character_property(&binding) == is_character_property
                    && self.int(&binding, "variableIndex") == index
                {
                    found.extend(self.symbols.parents(set).map(|bindable| (bindable.clone(), binding.clone())));
                }
            }
        }
        found
    }

    fn of_variable(&self, object: Option<Place>, list: &str, index: i32) -> Option<Place> {
        let list = object?.field(self.document, list)?;
        list.item(usize::try_from(index).ok()?).target(self.document)
    }

    /// The `hkbVariableInfo` of a variable.
    pub fn variable_info(&self, index: i32) -> Option<Place> {
        self.of_variable(self.symbols.graph_data.clone(), "variableInfos", index)
    }

    /// The `hkbVariableBounds` of a variable.
    pub fn variable_bounds(&self, index: i32) -> Option<Place> {
        self.of_variable(self.symbols.graph_data.clone(), "variableBounds", index)
    }

    /// The `hkbVariableValue` that a variable begins with.
    pub fn variable_value(&self, index: i32) -> Option<Place> {
        let values = self.symbols.graph_data.as_ref()?.target_in(self.document, "variableInitialValues");
        self.of_variable(values, "wordVariableValues", index)
    }
}

/// What C# calls the class of a value that has no fields.
fn class_of_value(value: &Value) -> &'static str {
    match value {
        Value::Bool(_) => "Boolean",
        Value::Int(_) => "Int32",
        Value::UInt(_) => "UInt32",
        Value::Float(_) => "Single",
        Value::Double(_) => "Double",
        Value::String(_) => "String",
        Value::Vector4(_) => "Vector4",
        Value::Quaternion(_) => "Quaternion",
        Value::Array(_) => "List`1",
        _ => "Object",
    }
}
