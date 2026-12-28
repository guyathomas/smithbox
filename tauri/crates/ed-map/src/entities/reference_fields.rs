use std::sync::Arc;

use sb_fields::{FieldDesc, FieldType, Items, Node, Object, Step, TypeDesc, Value};
use sb_msb::ParamId;

use super::per_type::PerType;

/// Which list a field refers to, as for the program that writes the file: a `CollisionName` of Dark Souls names a map
/// piece. For events the kind matters too, because those of different kinds can share a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Scope {
    pub(super) list: ParamId,
    pub(super) kind: Option<String>,
}

impl Scope {
    /// Where the name is looked for.
    pub fn list(&self) -> ParamId {
        self.list
    }

    /// `None` for a field that refers to nothing, or to a model. Models aren't objects, and are saved by name alone.
    fn of(field: &FieldDesc) -> Option<Self> {
        let ty = field.attribute("MSBReference")?.arg("ReferenceType")?;
        let mut classes = ty.split('+').skip(1);
        let (list, kind) = match classes.next() {
            Some("Part") => (ParamId::Parts, None),
            Some("Region") => (ParamId::Regions, None),
            Some("Event") => (ParamId::Events, classes.next().map(str::to_owned)),
            None if ty.ends_with(".IMsbRegion") => (ParamId::Regions, None),
            _ => return None,
        };
        Some(Self { list, kind })
    }
}

/// A field that has references.
#[derive(Debug)]
pub(super) enum Holds {
    /// It has a name or several. Those of models have no scope.
    Names(Option<Scope>),
    /// It has objects inside that may have some.
    Objects,
}

/// The fields of a type that have references, by index and in their order.
pub(super) static REFERENCE_FIELDS: PerType<Arc<[(usize, Holds)]>> = PerType::new(|ty| fields_of(ty).into());

fn fields_of(ty: &TypeDesc) -> Vec<(usize, Holds)> {
    let holds = |field: &FieldDesc| match field.attribute("MSBReference") {
        Some(_) => Some(Holds::Names(Scope::of(field))),
        None => has_references(&field.ty).then_some(Holds::Objects),
    };
    ty.visible().filter_map(|(index, field)| Some((index, holds(field)?))).collect()
}

fn has_references(ty: &FieldType) -> bool {
    match ty {
        FieldType::Object(ty) => !REFERENCE_FIELDS.of(ty).is_empty(),
        FieldType::AnyOf(_, types) => types.iter().any(|ty| !REFERENCE_FIELDS.of(ty).is_empty()),
        FieldType::Optional(ty) | FieldType::List(ty) | FieldType::Array(ty, _) => has_references(ty),
        _ => false,
    }
}

/// Calls `visit` with the names in a field, each with its index if there can be several. Empty ones refer to nothing.
pub(super) fn for_each_name(object: &dyn Object, field: usize, visit: &mut dyn FnMut(Option<usize>, &str)) {
    let mut name = |index, value: &Value| {
        if let Some(name) = value.as_str().filter(|name| !name.is_empty()) {
            visit(index, name);
        }
    };
    match object.get_at(field) {
        Some(Value::Array(values)) => values.iter().enumerate().for_each(|(index, value)| name(Some(index), value)),
        Some(value) => name(None, &value),
        None => {}
    }
}

/// All nonempty references to parts. Paths include array indices and nested
/// structures so the map port can clear and restore precisely the affected slots.
pub fn part_references(object: &dyn Object) -> Vec<(sb_fields::FieldPath, String)> {
    let mut names = Vec::new();
    visit_references(object, &mut |steps, scope, name| {
        if scope.list() == ParamId::Parts {
            names.push((steps.to_vec().into(), name.to_owned()));
        }
    });
    names
}

type Visit<'a> = dyn FnMut(&[Step], &Scope, &str) + 'a;

/// Calls `visitor` with every name in an object that refers to a part, region or event, and with the way to it. In the
/// order of the fields, with those inside of others, such as `Shape.Children[0].RegionName`, which the C# overlooks.
pub(crate) fn visit_references(object: &dyn Object, visitor: &mut Visit) {
    visit(object, &mut Vec::new(), visitor);
}

fn visit(object: &dyn Object, steps: &mut Vec<Step>, visitor: &mut Visit) {
    let ty = object.object_type();
    for (field, holds) in REFERENCE_FIELDS.of(&ty).iter() {
        let Some(name) = ty.fields.get(*field).map(|field| field.name.to_string()) else { continue };
        steps.push(Step::Field(name));
        match (holds, object.node_at(*field)) {
            (Holds::Names(Some(scope)), _) => for_each_name(object, *field, &mut |index, name| {
                steps.extend(index.map(Step::Index));
                visitor(steps, scope, name);
                steps.truncate(steps.len() - usize::from(index.is_some()));
            }),
            (Holds::Objects, Node::Object(inner)) => visit(inner, steps, visitor),
            (Holds::Objects, Node::Items(items)) => visit_items(items, steps, visitor),
            _ => {}
        }
        steps.pop();
    }
}

fn visit_items(items: &dyn Items, steps: &mut Vec<Step>, visitor: &mut Visit) {
    for index in 0..items.len() {
        if let Node::Object(inner) = items.node_item(index) {
            steps.push(Step::Index(index));
            visit(inner, steps, visitor);
            steps.pop();
        }
    }
}
