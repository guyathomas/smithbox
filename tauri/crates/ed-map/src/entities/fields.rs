use std::collections::HashMap;
use std::sync::Arc;

use sb_fields::{FieldPath, FieldType, Items, Node, Object, Step, TypeDesc};

use super::per_type::PerType;

/// The index of a field of the object itself, ignoring case (`Entity.GetProperty`).
pub fn own_field(ty: &TypeDesc, name: &str) -> Option<usize> {
    ty.position(name)
        .or_else(|| ty.visible().find(|(_, field)| field.name.eq_ignore_ascii_case(name)).map(|(at, _)| at))
}

/// Finds a field by name, ignoring case (`PropFinderUtil`): one of the object itself, or else of what is inside its
/// fields. Those are searched in their order, each to its end before the next, with all items of lists and arrays.
///
/// The way can differ between objects of one type, as shapes have different fields and lists can be empty. Where it
/// can't, it is only looked for once.
pub fn find_field(object: &dyn Object, name: &str) -> Option<FieldPath> {
    let mut steps = Vec::new();
    find(object, &name.to_ascii_lowercase(), &mut steps).then(|| steps.into())
}

/// The way to every name that a type has somewhere, by the name in lower case.
type Ways = HashMap<String, Way>;

#[derive(Debug, Clone)]
enum Way {
    /// The same in every object.
    Always(Arc<[Step]>),
    Depends,
}

static WAYS: PerType<Arc<Ways>> = PerType::new(|ty| Arc::new(ways(ty)));

fn ways(ty: &TypeDesc) -> Ways {
    let mut ways = Ways::new();
    for (_, field) in ty.visible() {
        let way = Way::Always(Arc::new([Step::Field(field.name.to_string())]));
        ways.entry(field.name.to_ascii_lowercase()).or_insert(way);
    }
    for (_, field) in ty.visible() {
        let start = [Step::Field(field.name.to_string())];
        for (name, way) in inside(&field.ty) {
            let way = match way {
                Way::Always(rest) => Way::Always(start.iter().chain(rest.iter()).cloned().collect()),
                Way::Depends => Way::Depends,
            };
            ways.entry(name).or_insert(way);
        }
    }
    ways
}

/// The ways from a field on.
fn inside(ty: &FieldType) -> Ways {
    let depends = |ways: Ways| ways.into_keys().map(|name| (name, Way::Depends)).collect();
    match ty {
        FieldType::Object(ty) => WAYS.of(ty).as_ref().clone(),
        FieldType::AnyOf(_, types) => depends(types.iter().flat_map(|ty| WAYS.of(ty).as_ref().clone()).collect()),
        FieldType::Optional(ty) | FieldType::List(ty) => depends(inside(ty)),
        FieldType::Array(ty, 0) => depends(inside(ty)),
        FieldType::Array(ty, _) => {
            let first = |way| match way {
                Way::Always(rest) => Way::Always([Step::Index(0)].iter().chain(rest.iter()).cloned().collect()),
                Way::Depends => Way::Depends,
            };
            inside(ty).into_iter().map(|(name, way)| (name, first(way))).collect()
        }
        _ => Ways::new(),
    }
}

/// Adds the steps to the field if there is one. `name` is in lower case.
fn find(object: &dyn Object, name: &str, steps: &mut Vec<Step>) -> bool {
    let ty = object.object_type();
    match WAYS.of(&ty).get(name) {
        None => return false,
        Some(Way::Always(way)) => {
            steps.extend_from_slice(way);
            return true;
        }
        Some(Way::Depends) => {}
    }
    let found = ty.visible().any(|(index, field)| {
        steps.push(Step::Field(field.name.to_string()));
        let found = match object.node_at(index) {
            Node::Object(inner) => find(inner, name, steps),
            Node::Items(items) => find_item(items, name, steps),
            Node::Leaf => false,
        };
        if !found {
            steps.pop();
        }
        found
    });
    found
}

fn find_item(items: &dyn Items, name: &str, steps: &mut Vec<Step>) -> bool {
    (0..items.len()).any(|index| {
        let Node::Object(inner) = items.node_item(index) else { return false };
        steps.push(Step::Index(index));
        let found = find(inner, name, steps);
        if !found {
            steps.pop();
        }
        found
    })
}
