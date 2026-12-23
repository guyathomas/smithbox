//! Sets every field of a type by its C# name and reads it back.
// Also used by sb-mapfiles and sb-nav

use sb_fields::{snapshot, Described, EnumValue, Field, FieldType, ObjectValue, Value};
use sb_io::{Color, Vector2, Vector3, Vector4};
use serde::Serialize;
use serde_json::{Map, Value as Json};
use std::collections::BTreeSet;
use std::fmt::Debug;

/// Checks that each field changes the Rust field of the same name and nothing else, that no Rust field is without one, and
/// that a copy has them all. `other_names` are pairs of a C# and a Rust name that differ in more than underscores and case.
/// Returns the C# name of the type.
///
/// The bounds are what an object of a map needs.
pub fn set_every_field<T>(other_names: &[(&str, &str)]) -> String
where
    T: Described + Field + Serialize + Default + Clone + Debug + PartialEq + Send + Sync + 'static,
{
    let desc = T::describe();
    let mut object = T::default();
    let mut left: Vec<String> = members(&object).keys().cloned().collect();
    for (index, field) in desc.fields.iter().enumerate() {
        let path = format!("{}.{}", desc.name, field.name);
        let before = members(&object);
        let mut expected = snapshot(&object);
        let new = field.ty.convert(other(&field.ty, &expected.fields[index])).unwrap();
        assert_ne!(new, expected.fields[index], "{path}");

        object.set_at(index, new.clone()).unwrap_or_else(|error| panic!("{path}: {error}"));
        assert_eq!(object.get_at(index), Some(new.clone()), "{path}");
        expected.fields[index] = new;
        assert_eq!(snapshot(&object), expected, "{path} changes other fields");

        let after = members(&object);
        let changed: Vec<_> = before.keys().filter(|key| before[*key] != after[*key]).collect();
        let rust_name = other_names.iter().find(|(name, _)| *name == field.name).map_or(&*field.name, |(_, name)| name);
        assert_eq!(changed.len(), 1, "{path} changes {changed:?}");
        assert_eq!(plain(changed[0]), plain(rust_name), "{path} is another field");
        left.retain(|name| name != changed[0]);
    }
    assert!(left.is_empty(), "{} doesn't have {left:?}", desc.name);

    let mut copy = T::default();
    copy.set(snapshot(&object).into()).unwrap();
    assert_eq!(copy, object);
    assert_eq!(copy.clone(), object);
    desc.name.to_string()
}

/// The names of the types in files of `MapFieldsFixtures.cs`.
pub fn csharp_types(files: &[&str]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for file in files {
        let json: Json = serde_json::from_str(file).unwrap();
        names.extend(json["Types"].as_object().unwrap().keys().cloned());
    }
    names
}

/// The fields as Rust calls them.
fn members<T: Serialize>(object: &T) -> Map<String, Json> {
    match serde_json::to_value(object).unwrap() {
        Json::Object(members) => members,
        other => panic!("{other} is no struct"),
    }
}

fn plain(name: &str) -> String {
    name.replace('_', "").to_lowercase()
}

/// A value of the type that isn't this one.
fn other(ty: &FieldType, value: &Value) -> Value {
    match ty {
        FieldType::Bool => (*value != true.into()).into(),
        FieldType::String => "00112233-4455-6677-8899-aabbccddeeff".into(),
        FieldType::F32 => 7.5f32.into(),
        FieldType::Vector2 => Vector2::new(7.5, 8.5).into(),
        FieldType::Vector3 => Vector3::new(7.5, 8.5, 9.5).into(),
        FieldType::Vector4 => Vector4::new(7.5, 8.5, 9.5, 10.5).into(),
        FieldType::Color => Color { r: 7, g: 8, b: 9, a: 10 }.into(),
        FieldType::Enum(desc) => {
            let current = value.as_integer();
            let option = desc.options.iter().find(|option| Some(option.value.into()) != current).unwrap();
            EnumValue { ty: desc.clone(), value: option.value }.into()
        }
        FieldType::List(item) => Value::Array(vec![other(item, &item.default_value())]),
        FieldType::Array(item, len) => {
            Value::Array((0..*len).map(|index| other(item, &value.item(index).unwrap())).collect())
        }
        FieldType::Object(desc) => {
            let mut object = ObjectValue::new(desc.clone());
            object.fields[0] = other(&desc.fields[0].ty, &object.fields[0]);
            object.into()
        }
        FieldType::Optional(inner) => other(inner, &inner.default_value()),
        _ => 77.into(),
    }
}
