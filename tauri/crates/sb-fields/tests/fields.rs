use sb_fields::*;
use sb_io::{Color, Vector2, Vector3};
use serde_json::json;
use std::sync::Arc;

named_values! {
    /// A number with some names.
    pub Kind: u8 as "Test.Kind" {
        FIRST "First" = 0,
        SECOND "Second" = 1,
    }
}

any_of! {
    #[derive(Debug, Clone, PartialEq)]
    pub enum Shape as "Test.Shape" {
        Point as "Test.Shape+Point" {},
        Box as "Test.Shape+Box" { width "Width": f32 = 1.0, tags "Tags" (private_set) [Tagged]: Vec<u8> = vec![1] },
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Inner {
    pub entity_id: u32,
    pub offsets: [i16; 3],
    pub inner: Option<Box<Inner>>,
}

impl Default for Inner {
    fn default() -> Self {
        Self { entity_id: 5, offsets: [-1; 3], inner: None }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Outer {
    pub name: Option<String>,
    pub position: Vector3,
    pub color: Color,
    pub kind: Kind,
    pub shape: Shape,
    pub data: Inner,
    pub children: Vec<Inner>,
    pub mask: [u8; 4],
    pub names: Vec<Option<String>>,
    pub big: i64,
    pub flag: bool,
    pub double: f64,
    pub other_id: i32,
}

impl Default for Outer {
    fn default() -> Self {
        Self {
            name: None,
            position: Vector3::default(),
            color: Color::default(),
            kind: Kind::SECOND,
            shape: Shape::Point {},
            data: Inner::default(),
            children: Vec::new(),
            mask: [0; 4],
            names: Vec::new(),
            big: 0,
            flag: false,
            double: 0.0,
            other_id: -1,
        }
    }
}

fields! {
    Inner as "Test.Inner" {
        entity_id "EntityID" [Entity, Reference(Type = "Test.Outer"), Reference(Type = "Test.Inner")],
        offsets "Offsets",
        inner "Inner",
    }
    Outer as "Test.Outer" {
        name "Name",
        position "Position",
        color "Color",
        kind "Kind",
        shape "Shape",
        data "Data" (private_set),
        children "Children",
        mask "Mask",
        names "Names",
        big "Big",
        flag "Flag",
        double "Double",
        other_id "OtherID" (hidden),
    }
}

fn sample() -> Outer {
    let child = Inner { entity_id: 9, offsets: [1, 2, 3], inner: Some(Box::default()) };
    Outer {
        name: Some("a".into()),
        position: Vector3::new(1.0, 2.5, f32::NAN),
        color: Color { r: 1, g: 2, b: 3, a: 4 },
        kind: Kind(7),
        shape: Shape::Box { width: 2.0, tags: vec![1, 2] },
        data: child.clone(),
        children: vec![Inner::default(), child],
        mask: [1, 2, 3, 4],
        names: vec![None, Some("b".into())],
        big: i64::MAX,
        flag: true,
        double: f64::NEG_INFINITY,
        other_id: 3,
    }
}

#[test]
fn describes_types() {
    let desc = Outer::describe();
    assert_eq!(desc.name, "Test.Outer");
    let names: Vec<_> = desc.visible().map(|(_, field)| field.name.as_ref()).collect();
    let expected =
        ["Name", "Position", "Color", "Kind", "Shape", "Data", "Children", "Mask", "Names", "Big", "Flag", "Double"];
    assert_eq!(names, expected);
    assert_eq!(desc.fields.len(), 13);
    assert_eq!(desc.field("OtherID"), None);
    assert_eq!(desc.field("Data").unwrap().access, Access::PrivateSet);
    assert_eq!(desc.field("Kind").unwrap().default.to_string(), "Second");
    assert_eq!(desc.field("Mask").unwrap().ty, FieldType::Array(Box::new(FieldType::U8), 4));

    let id = Inner::describe();
    let id = id.field("EntityID").unwrap();
    assert_eq!(id.default, Value::U32(5));
    assert!(id.attribute("Entity").unwrap().args.is_empty());
    assert_eq!(id.attributes[2].arg("Type"), Some("Test.Inner"));

    assert_eq!(
        serde_json::to_value(id).unwrap(),
        json!({
            "name": "EntityID", "type": { "kind": "uint" }, "default": 5, "access": "readWrite",
            "attributes": [
                { "name": "Entity", "args": {} },
                { "name": "Reference", "args": { "Type": "Test.Outer" } },
                { "name": "Reference", "args": { "Type": "Test.Inner" } },
            ],
        })
    );
    assert_eq!(
        serde_json::to_value(&desc.field("Shape").unwrap().ty).unwrap(),
        json!({ "kind": "anyOf", "name": "Test.Shape", "types": ["Test.Shape+Point", "Test.Shape+Box"] })
    );
    assert_eq!(
        serde_json::to_value(&desc.field("Kind").unwrap().ty).unwrap(),
        json!({
            "kind": "enum",
            "enum": { "name": "Test.Kind", "options": [{ "name": "First", "value": 0 }, { "name": "Second", "value": 1 }] },
        })
    );
    assert_eq!(
        serde_json::to_value(&desc.field("Name").unwrap().ty).unwrap(),
        json!({ "kind": "string", "optional": true })
    );
}

#[test]
fn finds_fields_by_name() {
    let desc = Outer::describe();
    let find = |name: &str| desc.find(name).map(|path| path.to_string());
    assert_eq!(find("big"), Some("Big".into()));
    assert_eq!(find("entityid"), Some("Data.EntityID".into()));
    assert_eq!(find("OtherID"), None);
    assert_eq!(find("nothing"), None);
}

#[test]
fn parses_paths() {
    for text in ["A", "A.B[3].C", "A[0][12].B"] {
        assert_eq!(text.parse::<FieldPath>().unwrap().to_string(), text);
    }
    for text in [
        "",
        ".",
        "A.",
        ".A",
        "A..B",
        "[1]",
        "A[",
        "A[]",
        "A[x]",
        "A[+1]",
        "A]",
        "A[1]b",
        "A[1",
        "A[99999999999999999999]",
    ] {
        assert_eq!(text.parse::<FieldPath>(), Err(FieldError::InvalidPath(text.into())), "{text}");
    }
    let path: FieldPath = serde_json::from_value(json!("A[1].B")).unwrap();
    assert_eq!(serde_json::to_value(&path).unwrap(), json!("A[1].B"));
}

#[test]
fn gets_by_path() {
    let outer = sample();
    let text = |path: &str| get(&outer, path).unwrap().to_string();
    assert_eq!(text("Name"), "a");
    assert_eq!(text("Position.Y"), "2.5");
    assert_eq!(text("Color.A"), "4");
    assert_eq!(text("Kind"), "7");
    assert_eq!(text("Shape"), "Test.Shape+Box");
    assert_eq!(text("Shape.Tags[1]"), "2");
    assert_eq!(text("Data.Offsets[2]"), "3");
    assert_eq!(text("Children[1].Inner.EntityID"), "5");
    assert_eq!(text("Mask"), "[1, 2, 3, 4]");
    assert_eq!(get(&outer, "Names[0]"), Ok(Value::Null));
    assert_eq!(get(&outer, "Children[1].Inner.Inner"), Ok(Value::Null));

    let absent = |path: &str| Err(FieldError::Absent(path.into()));
    for path in ["Name.X", "Position.W", "Data[0]", "Mask.A", "Children[0].Inner.EntityID", "Big[0]"] {
        assert_eq!(get(&outer, path), absent(path), "{path}");
        assert_eq!(set(&mut sample(), path, Value::I32(0)), absent(path), "{path}");
    }
    let unknown = FieldError::UnknownField { type_name: "Test.Outer".into(), field: "OtherID".into() };
    assert_eq!(get(&outer, "OtherID"), Err(unknown));
    assert_eq!(get(&outer, "Mask[4]"), Err(FieldError::OutOfRange { index: 4, len: 4 }));
    assert_eq!(get(&outer, "Children[2].EntityID"), Err(FieldError::OutOfRange { index: 2, len: 2 }));
}

#[test]
fn sets_by_path() {
    let mut outer = sample();
    assert_eq!(set(&mut outer, "Data.EntityID", Value::I64(77)), Ok(Value::U32(9)));
    assert_eq!(outer.data.entity_id, 77);
    assert_eq!(set(&mut outer, "Position.X", Value::I32(-4)), Ok(Value::F32(1.0)));
    assert_eq!(outer.position.x, -4.0);
    set(&mut outer, "Color.G", Value::U8(200)).unwrap();
    assert_eq!(outer.color.g, 200);
    set(&mut outer, "Children[0].Offsets[1]", Value::F32(8.0)).unwrap();
    assert_eq!(outer.children[0].offsets, [-1, 8, -1]);
    set(&mut outer, "Shape.Width", Value::F64(0.1)).unwrap();
    assert_eq!(outer.shape, Shape::Box { width: 0.1, tags: vec![1, 2] });
    set(&mut outer, "Kind", Value::I32(0)).unwrap();
    assert_eq!(outer.kind, Kind::FIRST);
    set(&mut outer, "Name", Value::Null).unwrap();
    assert_eq!(outer.name, None);
    set(&mut outer, "Flag", Value::U8(0)).unwrap();
    assert!(!outer.flag);

    let shape = get(&Outer::default(), "Shape").unwrap();
    set(&mut outer, "Shape", shape).unwrap();
    assert_eq!(outer.shape, Shape::Point {});
}

#[test]
fn refuses_values_that_do_not_fit() {
    let original = sample();
    let refused: [(&str, Value); 14] = [
        ("Data.EntityID", Value::I32(-1)),
        ("Data.EntityID", Value::F32(0.5)),
        ("Data.EntityID", Value::F64(f64::NAN)),
        ("Data.EntityID", Value::String("1".into())),
        ("Kind", Value::I32(256)),
        ("Flag", Value::I32(2)),
        ("Position.X", Value::F64(1e300)),
        ("Position", Value::Vector2(Vector2::default())),
        ("Mask", Value::Bytes(vec![0; 3])),
        ("Mask", Value::Array(vec![Value::I32(0), Value::I32(0), Value::I32(0), Value::I32(300)])),
        ("Data.Offsets", Value::Array(vec![Value::I32(0), Value::I32(0), Value::I32(40000)])),
        ("Data", Value::Null),
        ("Shape", get(&original, "Data").unwrap()),
        ("Big", Value::U64(u64::MAX)),
    ];
    for (path, value) in refused {
        let mut outer = original.clone();
        let result = set(&mut outer, path, value.clone());
        assert!(matches!(result, Err(FieldError::Mismatch { .. })), "{path} = {value:?}: {result:?}");
        assert!(diff(&outer, &original, 9).is_empty());
    }
    let message = set(&mut sample(), "Data.EntityID", Value::I32(-1)).unwrap_err().to_string();
    assert_eq!(message, "-1 is not a valid uint");
}

#[test]
fn edits_lists() {
    let mut outer = sample();
    insert(&mut outer, "Children", 2, None).unwrap();
    assert_eq!(outer.children[2], Inner::default());
    let copy = get(&outer, "Children[1]").unwrap();
    insert(&mut outer, "Children", 0, Some(copy.clone())).unwrap();
    assert_eq!(outer.children[0], outer.children[2]);
    assert_eq!(remove(&mut outer, "Children", 0), Ok(copy));
    assert_eq!(outer.children.len(), 3);
    insert(&mut outer, "Shape.Tags", 0, Some(Value::I32(9))).unwrap();
    assert_eq!(outer.shape, Shape::Box { width: 2.0, tags: vec![9, 1, 2] });

    assert_eq!(insert(&mut outer, "Mask", 0, None), Err(FieldError::FixedLength));
    assert_eq!(remove(&mut outer, "Data.Offsets", 0), Err(FieldError::FixedLength));
    assert_eq!(insert(&mut outer, "Children", 4, None), Err(FieldError::OutOfRange { index: 4, len: 3 }));
    assert_eq!(remove(&mut outer, "Children", 3), Err(FieldError::OutOfRange { index: 3, len: 3 }));
    assert_eq!(remove(&mut outer, "Big", 0), Err(FieldError::Absent("Big".into())));
}

#[test]
fn compares() {
    let left = sample();
    assert_eq!(diff(&left, &left.clone(), 100), []);
    let mut right = sample();
    right.data.offsets[1] = 50;
    right.children[1].inner = None;
    right.children[0].entity_id = 1;
    right.names.pop();
    right.shape = Shape::Point {};
    right.other_id = 100;
    let paths = |max| diff(&left, &right, max).into_iter().map(|d| d.path.to_string()).collect::<Vec<_>>();
    assert_eq!(paths(100), ["Shape", "Data.Offsets[1]", "Children[0].EntityID", "Children[1].Inner", "Names"]);
    assert_eq!(paths(2).len(), 2);
    let found = &diff(&left, &right, 100)[1];
    assert_eq!((&found.left, &found.right), (&Value::I16(2), &Value::I16(50)));
}

#[test]
fn walks() {
    let mut paths = Vec::new();
    walk(&Outer { children: vec![Inner::default()], ..Outer::default() }, &mut |path, field, value| {
        paths.push(format!("{path} {} {value}", field.name));
    });
    let expected = [
        "Name Name ",
        "Position Position 0, 0, 0",
        "Color Color 0, 0, 0, 0",
        "Kind Kind Second",
        "Data.EntityID EntityID 5",
        "Data.Offsets[0] Offsets -1",
        "Data.Offsets[1] Offsets -1",
        "Data.Offsets[2] Offsets -1",
        "Data.Inner Inner ",
        "Children[0].EntityID EntityID 5",
        "Children[0].Offsets[0] Offsets -1",
        "Children[0].Offsets[1] Offsets -1",
        "Children[0].Offsets[2] Offsets -1",
        "Children[0].Inner Inner ",
        "Mask[0] Mask 0",
        "Mask[1] Mask 0",
        "Mask[2] Mask 0",
        "Mask[3] Mask 0",
        "Big Big 0",
        "Flag Flag false",
        "Double Double 0",
    ];
    assert_eq!(paths, expected);
}

#[test]
fn snapshots_and_copies() {
    let outer = sample();
    let copy = snapshot(&outer);
    let mut other = Outer::default();
    assign(&mut other, &copy).unwrap();
    assert_eq!(other.other_id, 3);
    assert_eq!(snapshot(&other), copy);
    assert!(assign(&mut Inner::default(), &copy).is_err());

    #[derive(Clone, Default)]
    struct Other {
        name: String,
        big: i64,
        kind: Vector3,
    }
    fields! {
        Other as "Test.Other" { name "Name", big "Big", kind "Kind" }
    }
    let mut target = Other::default();
    copy_matching(&outer, &mut target);
    assert_eq!((target.name.as_str(), target.big, target.kind), ("a", i64::MAX, Vector3::default()));
}

#[test]
fn json_form() {
    let mut outer = sample();
    outer.position.x = f32::from_bits(0x7FC0_0001);
    outer.position.y = 0.1;
    let json = serde_json::to_value(snapshot(&outer)).unwrap();
    let inner = json!({ "EntityID": 9, "Offsets": [1, 2, 3], "Inner": { "EntityID": 5, "Offsets": [-1, -1, -1], "Inner": null } });
    let expected = json!({
        "Name": "a",
        "Position": { "x": "NaN(7FC00001)", "y": 0.1, "z": "NaN" },
        "Color": { "r": 1, "g": 2, "b": 3, "a": 4 },
        "Kind": 7,
        "Shape": { "$type": "Test.Shape+Box", "Width": 2.0, "Tags": [1, 2] },
        "Data": inner,
        "Children": [{ "EntityID": 5, "Offsets": [-1, -1, -1], "Inner": null }, inner],
        "Mask": [1, 2, 3, 4],
        "Names": [null, "b"],
        "Big": "9223372036854775807",
        "Flag": true,
        "Double": "-Infinity",
    });
    assert_eq!(json.to_string(), expected.to_string());

    let read = ObjectValue::from_json(&Outer::describe(), &json).unwrap();
    let mut back = Outer::default();
    assign(&mut back, &read).unwrap();
    outer.other_id = -1;
    assert!(diff(&back, &outer, 1).is_empty());
    assert_eq!(back.position.x.to_bits(), 0x7FC0_0001);
    assert_eq!(serde_json::to_string(&snapshot(&back)).unwrap(), json.to_string());

    let tricky = 7.038531e-26f32;
    let read = FieldType::F32.from_json(&serde_json::to_value(Value::F32(tricky)).unwrap());
    assert_eq!(read, Ok(Value::F32(tricky)));

    let named = json!({ "Kind": "second", "Big": 5, "Unknown": 1 });
    let read = ObjectValue::from_json(&Outer::describe(), &named).unwrap();
    assert_eq!(read.get("Big"), Some(&Value::I64(5)));
    assert_eq!(read.get("Kind").unwrap().to_string(), "Second");
    for bad in
        [json!([]), json!({ "Mask": [1] }), json!({ "Kind": 300 }), json!({ "Shape": {} }), json!({ "Big": "x" })]
    {
        assert!(ObjectValue::from_json(&Outer::describe(), &bad).is_err(), "{bad}");
    }
}

#[test]
fn parses_text() {
    let desc = Outer::describe();
    let parse = |name: &str, text: &str| desc.field(name).unwrap().ty.parse(text).map(|value| value.to_string());
    for (name, text) in [
        ("Name", "x y"),
        ("Position", "1, 2.5, -3"),
        ("Color", "1, 2, 3, 4"),
        ("Kind", "First"),
        ("Kind", "9"),
        ("Big", "-5"),
        ("Flag", "true"),
        ("Double", "0.1"),
        ("Double", "NaN"),
    ] {
        assert_eq!(parse(name, text).as_deref(), Ok(text), "{name}");
    }
    assert_eq!(parse("Color", "1,2,3").as_deref(), Ok("1, 2, 3, 255"));
    assert_eq!(parse("Flag", "1").as_deref(), Ok("true"));
    for (name, text) in [
        ("Position", "1, 2"),
        ("Color", "1, 2, 300"),
        ("Kind", "Third"),
        ("Kind", "256"),
        ("Big", "1.5"),
        ("Flag", ""),
        ("Mask", "1"),
    ] {
        assert!(parse(name, text).is_err(), "{name}");
    }
}

/// An object whose fields are only known at run time, such as a param row.
#[test]
fn run_time_types() {
    let field = |name: String, ty: FieldType| FieldDesc {
        name: name.clone().into(),
        default: ty.default_value(),
        ty,
        attributes: vec![Attribute {
            name: "Label".into(),
            args: vec![("Text".into(), format!("the {name}").into())].into(),
        }],
        access: Access::ReadWrite,
    };
    let field = |name: &str, ty| field(name.to_string(), ty);
    let nested = TypeDesc {
        name: "Nested".into(),
        variant_of: None,
        fields: vec![field("Values", FieldType::Array(Box::new(FieldType::I16), 2)), field("Text", FieldType::String)],
    };
    let ty = TypeRef::Shared(Arc::new(TypeDesc {
        name: "Row".into(),
        variant_of: None,
        fields: vec![
            field("Id", FieldType::I32),
            field("Items", FieldType::List(Box::new(FieldType::Object(TypeRef::Shared(Arc::new(nested)))))),
            field("Point", FieldType::Vector2),
        ],
    }));
    let mut row = ObjectValue::new(ty);
    let label = row.ty.field("Point").unwrap().attribute("Label").unwrap();
    assert_eq!(label.arg("Text"), Some("the Point"));
    set(&mut row, "Id", Value::U8(3)).unwrap();
    insert(&mut row, "Items", 0, None).unwrap();
    set(&mut row, "Items[0].Values[1]", Value::I32(-9)).unwrap();
    set(&mut row, "Items[0].Text", Value::from("t")).unwrap();
    set(&mut row, "Point.Y", Value::I32(2)).unwrap();
    assert!(set(&mut row, "Items[0].Values[1]", Value::I32(40000)).is_err());
    assert_eq!(get(&row, "Items[0].Values[1]"), Ok(Value::I16(-9)));
    assert_eq!(
        serde_json::to_value(snapshot(&row)).unwrap(),
        json!({ "Id": 3, "Items": [{ "Values": [0, -9], "Text": "t" }], "Point": { "x": 0.0, "y": 2.0 } })
    );
    assert_eq!(set(&mut row, "Nothing", Value::Null).unwrap_err().to_string(), "Row has no field \"Nothing\"");

    let mut paths = Vec::new();
    walk(&row, &mut |path, field, value| paths.push(format!("{path} {} {value}", field.name)));
    let expected = ["Id Id 3", "Items[0].Values[0] Values 0", "Items[0].Values[1] Values -9", "Items[0].Text Text t"];
    assert_eq!(paths[..4], expected);
    assert_eq!(paths[4..], ["Point Point 0, 2"]);
    let mut other = row.clone();
    set(&mut other, "Items[0].Values[0]", Value::I32(1)).unwrap();
    set(&mut other, "Id", Value::I32(4)).unwrap();
    let found: Vec<_> = diff(&row, &other, 9).into_iter().map(|d| (d.path.to_string(), d.right)).collect();
    assert_eq!(found, [("Id".into(), Value::I32(4)), ("Items[0].Values[0]".into(), Value::I16(1))]);

    remove(&mut row, "Items", 0).unwrap();
    assert_eq!(get(&row, "Items"), Ok(Value::Array(Vec::new())));
    assert!(remove(&mut row, "Items", 0).is_err());
}

#[test]
fn explains_errors() {
    let mut outer = sample();
    let mut message = |path: &str, value: Value| set(&mut outer, path, value).unwrap_err().to_string();
    assert_eq!(message("Data..X", Value::Null), "\"Data..X\" is not a field path");
    assert_eq!(message("Dat", Value::Null), "Test.Outer has no field \"Dat\"");
    assert_eq!(message("Name.X", Value::Null), "there is nothing at \"Name.X\"");
    assert_eq!(message("Mask[4]", Value::U8(0)), "index 4 is out of range (there are 4)");
    assert_eq!(message("Mask", Value::Bytes(vec![1])), "[1] is not a valid byte[4]");
    assert_eq!(insert(&mut outer, "Mask", 0, None).unwrap_err().to_string(), "the number of items can't change");
    assert_eq!(FieldType::I16.parse("70000").unwrap_err().to_string(), "\"70000\" is not a valid short");
}

#[test]
fn parses_numbers_like_the_input_fields() {
    let parse = |ty: FieldType, text: &str| ty.parse(text).map(|value| value.to_string());
    for (ty, text, expected) in [
        (FieldType::F32, "1,5", "1.5"),
        (FieldType::F64, " -0,25 ", "-0.25"),
        (FieldType::F32, "１２．５", "12.5"),
        (FieldType::F32, "1e3", "1000"),
        (FieldType::F32, "inf", "inf"),
        (FieldType::F32, "-0", "-0"),
        (FieldType::I32, "+７", "7"),
        (FieldType::U32, "-0", "0"),
        (FieldType::U8, " +5 ", "5"),
        (FieldType::Vector2, "1.5,2", "1.5, 2"),
    ] {
        assert_eq!(parse(ty, text).as_deref(), Ok(expected), "{text}");
    }
    for (ty, text) in [
        (FieldType::F32, "1e39"),
        (FieldType::F64, "-1e309"),
        (FieldType::Vector2, "1, 1e39"),
        (FieldType::F32, "1,234.5"),
        (FieldType::F32, "1,2,3"),
        (FieldType::F32, ""),
        (FieldType::I32, "0x10"),
        (FieldType::I32, "1,5"),
        (FieldType::U32, "-1"),
        (FieldType::U32, "-"),
        (FieldType::I32, "12abc"),
    ] {
        assert!(parse(ty, text).is_err(), "{text}");
    }
    assert!(FieldType::F32.from_json(&json!(1e39)).is_err());
    assert_eq!(FieldType::F32.from_json(&json!("Infinity")), Ok(Value::F32(f32::INFINITY)));
}

/// Two versions of a param have the same name but not the same fields.
#[test]
fn types_with_other_fields_are_not_the_same() {
    let ty = |fields: &[&str]| {
        let field = |name: &&str| FieldDesc {
            name: name.to_string().into(),
            ty: FieldType::I32,
            default: Value::I32(0),
            attributes: Vec::new(),
            access: Access::ReadWrite,
        };
        let fields = fields.iter().map(field).collect();
        TypeRef::Shared(Arc::new(TypeDesc { name: "Row".into(), variant_of: None, fields }))
    };
    let mut old = ObjectValue::new(ty(&["Hp", "Mp"]));
    set(&mut old, "Hp", Value::I32(5)).unwrap();
    let mut new = ObjectValue::new(ty(&["Mp", "Hp"]));
    assert!(assign(&mut new, &old).is_err());
    assert_eq!(diff(&old, &new, 9).len(), 1);
    copy_matching(&old, &mut new);
    assert_eq!(get(&new, "Hp"), Ok(Value::I32(5)));
    let mut same = ObjectValue::new(ty(&["Hp", "Mp"]));
    assign(&mut same, &old).unwrap();
    assert_eq!(diff(&old, &same, 9), []);
}

#[test]
fn edits_lists_in_lists_of_run_time_types() {
    let list = |ty| FieldType::List(Box::new(ty));
    let ty = list(list(FieldType::I32));
    let field = FieldDesc {
        name: "Rows".into(),
        default: ty.default_value(),
        ty,
        attributes: Vec::new(),
        access: Access::ReadWrite,
    };
    let desc = TypeDesc { name: "Table".into(), variant_of: None, fields: vec![field] };
    let mut table = ObjectValue::new(TypeRef::Shared(Arc::new(desc)));
    insert(&mut table, "Rows", 0, None).unwrap();
    insert(&mut table, "Rows[0]", 0, None).unwrap();
    insert(&mut table, "Rows[0]", 1, Some(Value::U8(4))).unwrap();
    assert_eq!(get(&table, "Rows[0]"), Ok(Value::Array(vec![Value::I32(0), Value::I32(4)])));
    assert_eq!(remove(&mut table, "Rows[0]", 0), Ok(Value::I32(0)));
    assert!(insert(&mut table, "Rows[1]", 0, None).is_err());
    assert!(insert(&mut table, "Rows[0]", 0, Some(Value::from("x"))).is_err());
    assert_eq!(get(&table, "Rows[0][0]"), Ok(Value::I32(4)));
}

/// An enum of Rust that only has its named values, from a file format.
#[test]
fn a_closed_enum_only_takes_values_with_a_name() {
    let option = |name: &'static str, value| EnumOption { name: name.into(), value };
    let options = vec![option("Grapple", 1), option("Hang", 2)];
    let desc = EnumDesc { name: "Test.Edge".into(), repr: EnumRepr::U8, options: options.into(), closed: true };
    let open = FieldType::Enum(EnumRef::Shared(Arc::new(EnumDesc { closed: false, ..desc.clone() })));
    let closed = FieldType::Enum(EnumRef::Shared(Arc::new(desc)));

    for value in [1, 2] {
        assert_eq!(closed.convert(Value::I32(value)).unwrap().as_integer(), Some(value.into()));
    }
    for (ty, is_open) in [(&open, true), (&closed, false)] {
        assert_eq!(ty.convert(Value::I32(3)).is_ok(), is_open);
        assert_eq!(ty.parse("3").is_ok(), is_open);
        assert_eq!(ty.from_json(&json!(3)).is_ok(), is_open);
        assert!(ty.parse("hang").is_ok() && ty.from_json(&json!("Hang")).is_ok());
    }
    assert_eq!(open.default_value().as_integer(), Some(0));
    assert_eq!(closed.default_value().as_integer(), Some(1));
}

/// A field whose type allows more than the object does.
#[test]
fn assigning_changes_all_or_nothing() {
    struct Even([i32; 3]);

    impl Object for Even {
        fn object_type(&self) -> TypeRef {
            let field = |name: &'static str| FieldDesc {
                name: name.into(),
                ty: FieldType::I32,
                default: Value::I32(0),
                attributes: Vec::new(),
                access: Access::ReadWrite,
            };
            let fields = ["A", "B", "C"].map(field).into();
            TypeRef::Shared(Arc::new(TypeDesc { name: "Test.Even".into(), variant_of: None, fields }))
        }

        fn get_at(&self, index: usize) -> Option<Value> {
            self.0.as_slice().get(index).copied().map(Value::I32)
        }

        fn set_at(&mut self, index: usize, value: Value) -> Result<()> {
            match value {
                Value::I32(value) if value % 2 == 0 => self.0[index] = value,
                value => return Err(FieldError::Mismatch { expected: "even".into(), value: value.to_string() }),
            }
            Ok(())
        }
    }

    let mut object = Even([2, 4, 6]);
    let mut copy = snapshot(&object);
    copy.fields = vec![Value::I32(8), Value::I32(10), Value::I32(11)];
    assert!(assign(&mut object, &copy).is_err());
    assert_eq!(object.0, [2, 4, 6]);
    copy.fields[2] = Value::I32(12);
    assign(&mut object, &copy).unwrap();
    assert_eq!(object.0, [8, 10, 12]);
}
