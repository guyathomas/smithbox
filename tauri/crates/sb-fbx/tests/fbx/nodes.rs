//! What nodes and their values are read as.

use sb_fbx::{FbxNode, FbxProperty};

#[test]
fn names_end_at_the_first_separator() {
    let name_of = |text: &str| FbxProperty::from(text).as_object_name();
    assert_eq!(FbxProperty::object_name("Hips", "Model").as_object_name(), "Hips");
    assert_eq!(["Hips", "a\0\x01b\0\x01c", "\0\x01Model", "a\0b"].map(name_of), ["Hips", "a", "", "a\0b"]);
}

/// An array counts only if it is the node's one value, single numbers only if it isn't.
#[test]
fn numbers_come_from_one_array_or_from_single_values() {
    let node = |values: Vec<FbxProperty>| FbxNode { properties: values, ..FbxNode::new("A") };
    let numbers = |values| {
        let node = node(values);
        (node.doubles(), node.longs())
    };
    let array = || FbxProperty::from(vec![1.5, -2.5]);
    assert_eq!(numbers(vec![array()]), (vec![1.5, -2.5], vec![1, -2]));
    assert_eq!(numbers(vec![array(), 7.5.into(), "8".into(), 9.into()]), (vec![7.5, 9.0], vec![7, 9]));
    assert_eq!(numbers(vec![array(), array()]), (vec![], vec![]));
}
