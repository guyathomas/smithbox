//! Objects inside others, without copying them.

use sb_fields::{FieldPath, Node, Object, Step};

/// The object at a path.
pub(super) fn find<'a>(object: &'a dyn Object, path: &FieldPath) -> Option<&'a dyn Object> {
    let mut node = Node::Object(object);
    for step in path.steps() {
        node = match (node, step) {
            (Node::Object(object), Step::Field(name)) => object.node_at(object.object_type().position(name)?),
            (Node::Items(items), Step::Index(index)) => items.node_item(*index),
            _ => return None,
        };
    }
    match node {
        Node::Object(object) => Some(object),
        _ => None,
    }
}

/// A path that goes on inside what another one leads to.
pub(super) fn join(outer: &FieldPath, inner: &FieldPath) -> FieldPath {
    outer.steps().iter().chain(inner.steps()).cloned().collect::<Vec<_>>().into()
}

#[cfg(test)]
mod tests {
    use super::super::Node as MapNode;
    use super::*;

    #[test]
    fn an_object_inside_another() {
        let node = MapNode { name: "m10".into(), ..MapNode::default() };
        assert!(find(&node, &FieldPath::default()).is_some_and(|object| object.get_at(0) == Some("m10".into())));
        assert!(find(&node, &"Name".parse().unwrap()).is_none());
        assert!(find(&node, &"Nothing".parse().unwrap()).is_none());
        assert_eq!(join(&"A[2]".parse().unwrap(), &"B.C".parse().unwrap()).to_string(), "A[2].B.C");
    }
}
