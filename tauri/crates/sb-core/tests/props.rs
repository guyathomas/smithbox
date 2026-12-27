//! The commands of the property grid, over a struct with every type of field.

use std::collections::BTreeMap;
use std::sync::Arc;

use sb_contract::props as contract_props;
use sb_contract::*;
use sb_core::props::{self, rows_of, FieldChange, FieldOfRow, RowOptions};
use sb_edit::testing::assert_undo;
use sb_edit::*;
use sb_fields::{any_of, fields, named_values, FieldDesc, Object};
use sb_io::{Color, Quaternion, Vector2, Vector3, Vector4};
use sb_settings::settings::Localization;
use serde_json::{json, Value as Json};

named_values! {
    pub Kind: u8 as "Test.Kind" {
        FIRST "First" = 0,
        SECOND "Second" = 1,
    }
}

any_of! {
    #[derive(Debug, Clone, PartialEq)]
    pub enum Shape as "Test.Shape" {
        Point as "Test.Shape+Point" {},
        Box as "Test.Shape+Box" { width "Width": f32 = 1.0 },
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Inner {
    pub id: u32,
    pub parts: [i16; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Everything {
    pub flag: bool,
    pub small: i8,
    pub byte: u8,
    pub short: i16,
    pub word: u16,
    pub int: i32,
    pub uint: u32,
    pub long: i64,
    pub ulong: u64,
    pub float: f32,
    pub double: f64,
    pub text: String,
    pub two: Vector2,
    pub three: Vector3,
    pub four: Vector4,
    pub turn: Quaternion,
    pub color: Color,
    pub plain_color: Color,
    pub kind: Kind,
    pub shape: Shape,
    pub inner: Inner,
    pub maybe: Option<Inner>,
    pub name: Option<String>,
    pub children: Vec<Inner>,
    pub mask: [u8; 4],
    pub blob: Vec<u8>,
    pub numbers: Vec<i32>,
    pub version: i32,
    pub groups: [u32; 2],
}

impl Default for Everything {
    fn default() -> Self {
        Self {
            flag: true,
            small: -1,
            byte: 2,
            short: -3,
            word: 4,
            int: -5,
            uint: 6,
            long: i64::MIN,
            ulong: u64::MAX,
            float: 0.1,
            double: 5e-324,
            text: "text".to_owned(),
            two: Vector2::new(1.0, 2.5),
            three: Vector3::new(1.0, f32::from_bits(0x7FC0_0001), -0.0),
            four: Vector4::new(1.0, 2.0, 3.0, 4.0),
            turn: Quaternion::new(0.0, 0.0, 0.0, 1.0),
            color: Color { r: 1, g: 2, b: 3, a: 4 },
            plain_color: Color { r: 1, g: 2, b: 3, a: 4 },
            kind: Kind::SECOND,
            shape: Shape::Box { width: 2.0 },
            inner: Inner { id: 7, parts: [1, 2, 3] },
            maybe: None,
            name: None,
            children: vec![Inner { id: 1, ..Inner::default() }, Inner { id: 2, ..Inner::default() }],
            mask: [0, 255, 16, 1],
            blob: vec![1, 2],
            numbers: vec![10, 20],
            version: 3,
            groups: [8, 9],
        }
    }
}

fields! {
    Inner as "Test.Inner" { id "ID", parts "Parts" }
    Everything as "Test.Everything" {
        flag "Flag", small "Small", byte "Byte", short "Short", word "Word", int "Int", uint "UInt", long "Long",
        ulong "ULong", float "Float", double "Double", text "Text", two "Two", three "Three", four "Four", turn "Turn",
        color "Color" [SupportsAlpha(Supports = "True")],
        plain_color "PlainColor" [SupportsAlpha(Supports = "False")],
        kind "Kind", shape "Shape", inner "Inner" (private_set), maybe "Maybe", name "Name", children "Children",
        mask "Mask", blob "Blob", numbers "Numbers", version "Version" (read_only), groups "Groups" (private_set),
    }
}

const HISTORY: HistoryId = HistoryId { editor: "test", view: 0 };

struct Objects {
    doc: DocId,
    objects: BTreeMap<u32, Everything>,
}
impl Part for Objects {}

struct Provider;

impl Provider {
    fn find<'a>(project: &'a Project, target: &Target) -> Result<Vec<&'a Everything>> {
        let all = &project.parts.get::<Objects>()?.objects;
        target.objects.iter().map(|id| all.get(id).ok_or_else(|| AppError::not_found("gone"))).collect()
    }
}

impl PropertyProvider for Provider {
    fn rows(&self, project: &Project, target: &Target, open: &[String]) -> Result<Vec<PropertyRow>> {
        let objects = Self::find(project, target)?;
        let others: Vec<_> = objects[1..].iter().map(|&object| object as &dyn Object).collect();
        let vanilla = Everything::default();
        let words = project.shared.get::<Localization>();
        let columns = [(ColumnKind::Vanilla, Some(&vanilla as &dyn Object))];
        let options =
            RowOptions { others: &others, vanilla: Some(&vanilla), columns: &columns, ..RowOptions::new(&words, open) };
        Ok(rows_of(objects[0], &options))
    }
    fn action(&self, project: &Project, target: &Target, edit: &PropertyEdit) -> Result<Option<Box<dyn Action>>> {
        let words = project.shared.get::<Localization>();
        let mut changes = Vec::new();
        for (id, object) in target.objects.iter().zip(Self::find(project, target)?) {
            let change = FieldChange::of(object, edit, Some(&Everything::default()), &words)?;
            changes.extend(change.map(|change| (*id, change)));
        }
        Ok((!changes.is_empty()).then(|| Box::new(Change(changes)) as Box<dyn Action>))
    }
    fn docs(&self, project: &Project, _: &Target) -> Result<Vec<DocId>> {
        Ok(vec![project.parts.get::<Objects>()?.doc])
    }
    fn columns(&self, _: &Project, _: &Target) -> Result<Vec<PropertyColumn>> {
        let column = |label: &str, kind| PropertyColumn { label: label.to_owned(), kind };
        Ok(vec![column("Project", ColumnKind::Edited), column("Vanilla", ColumnKind::Vanilla)])
    }
    fn options(&self, _: &Project, name: &str) -> Result<Vec<contract_props::Choice>> {
        Ok(vec![contract_props::Choice { value: "1".to_owned(), label: name.to_owned() }])
    }
}

struct Change(Vec<(u32, FieldChange)>);

impl Change {
    fn swap(&mut self, project: &mut Project) -> Result<Changes> {
        let all = project.parts.get_mut::<Objects>()?;
        for (id, change) in &mut self.0 {
            change.swap(all.objects.get_mut(id).unwrap())?;
        }
        let ids = self.0.iter().map(|(id, _)| *id).collect();
        Ok(Changes { docs: vec![all.doc], ids: ChangedIds::These(ids), reveal: None })
    }
}

impl Action for Change {
    fn apply(&mut self, project: &mut Project, _: bool) -> Result<Changes> {
        self.swap(project)
    }
    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project)
    }
    fn describe(&self) -> Description {
        Description::new("edit")
    }
}

/// One adds a hint to a row, the other always fails.
struct Hint;
impl Decorator for Hint {
    fn decorate(&self, _: &Project, _: &Target, rows: &mut [PropertyRow]) -> Result<()> {
        rows[0].decorations.push(Decoration::hint("a hint"));
        Ok(())
    }
}
struct Broken;
impl Decorator for Broken {
    fn decorate(&self, _: &Project, _: &Target, _: &mut [PropertyRow]) -> Result<()> {
        Err(AppError::invalid("broken"))
    }
}

struct World {
    host: Arc<Host>,
    project: ProjectId,
    ids: Vec<u32>,
}

impl World {
    fn new() -> Self {
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        registry.module("sb-core/props", props::register);
        registry.provider("test/object", Arc::new(Provider));
        registry.decorator("test/object", Arc::new(Broken));
        registry.decorator("test/object", Arc::new(Hint));
        let host = Host::new(Shared::default(), registry);
        let mut ids = Vec::new();
        let fill = |project: &mut Project| {
            let doc = project.open_doc(DocKey::new("test", "file"), UnsavedRule::Differs)?;
            ids = project.ids(2).collect();
            let objects = ids.iter().map(|id| (*id, Everything::default())).collect();
            project.parts.insert(Objects { doc, objects });
            Ok(())
        };
        let project = host.add_project(fill).unwrap();
        Self { host, project, ids }
    }

    fn call(&self, name: &str, args: Json) -> Result<Json> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.project), args })?;
        Ok(serde_json::from_str(&answer.into_json()?).unwrap())
    }

    fn target(&self, objects: &[usize]) -> Json {
        json!({ "source": "test/object", "objects": objects.iter().map(|at| self.ids[*at]).collect::<Vec<_>>() })
    }

    fn rows(&self, objects: &[usize], open: &[&str]) -> Vec<Json> {
        let answer = self.call("props/rows", json!({ "target": self.target(objects), "open": open })).unwrap();
        answer["rows"].as_array().unwrap().clone()
    }

    fn send(&self, command: &str, objects: &[usize], edit: Json) -> Result<Json> {
        let history = json!({ "editor": "test", "view": 0 });
        self.call(command, json!({ "target": self.target(objects), "history": history, "edit": edit }))
    }

    fn set(&self, objects: &[usize], path: &str, text: &[&str]) -> Result<Json> {
        self.send("props/edit", objects, json!({ "kind": "Set", "path": path, "text": text }))
    }

    fn object(&self, at: usize) -> Everything {
        let read = |project: &Project| Ok(project.parts.get::<Objects>()?.objects[&self.ids[at]].clone());
        self.host.read_project(self.project, read).unwrap()
    }

    fn undo_steps(&self) -> usize {
        self.host.read_project(self.project, |project| Ok(project.steps(HISTORY).undo.len())).unwrap()
    }
}

fn row<'a>(rows: &'a [Json], path: &str) -> &'a Json {
    rows.iter().find(|row| row["path"] == path).unwrap_or_else(|| panic!("no row {path}"))
}

#[test]
fn bindings() {
    assert_bindings("sb-core/props", props::register);
}

#[test]
fn rows_of_every_type() {
    let world = World::new();
    let rows = world.rows(&[0], &[]);
    let text = |path: &str| row(&rows, path)["cells"][0]["text"].clone();
    let kind = |path: &str| row(&rows, path)["widget"]["kind"].as_str().unwrap().to_owned();
    for (path, widget, expected) in [
        ("Flag", "Bool", json!(["True"])),
        ("Small", "Number", json!(["-1"])),
        ("Long", "Number", json!(["-9223372036854775808"])),
        ("ULong", "Number", json!(["18446744073709551615"])),
        ("Float", "Number", json!(["0.1"])),
        ("Text", "Text", json!(["text"])),
        ("Two", "Vector", json!(["1", "2.5"])),
        ("Three", "Vector", json!(["1", "NaN", "-0"])),
        ("Turn", "Vector", json!(["0", "0", "0", "1"])),
        ("Color", "Color", json!(["1", "2", "3", "4"])),
        ("PlainColor", "Color", json!(["1", "2", "3"])),
        ("Kind", "Enum", json!(["Second"])),
        ("Shape", "Group", json!(["Box"])),
        ("Inner", "Group", json!(["Inner"])),
        ("Maybe", "Group", json!([])),
        ("Name", "Text", json!([""])),
        ("Children", "List", json!(["2"])),
        ("Mask", "Bytes", json!(["00 FF 10 01"])),
        ("Numbers", "List", json!(["2"])),
    ] {
        assert_eq!((kind(path).as_str(), text(path)), (widget, expected), "{path}");
    }
    assert_eq!(rows[0]["decorations"], json!([{ "kind": "Hint", "text": "a hint" }]));
    assert_eq!(row(&rows, "Children")["children"], 2);
    assert_eq!(row(&rows, "Children")["widget"]["resizable"], true);
    assert_eq!(row(&rows, "Groups")["widget"]["resizable"], false);
    assert_eq!(row(&rows, "Version")["readOnly"], true);
    assert!(rows.iter().all(|row| row["depth"] == 0 && row["cells"].as_array().unwrap().len() == 2));
    assert!(rows.iter().all(|row| row["cells"][0]["differs"] == false));
}

#[test]
fn groups_open_by_path() {
    let world = World::new();
    let rows = world.rows(&[0], &["Children", "Children[1]", "Inner", "Shape", "Groups"]);
    let paths: Vec<_> = rows.iter().filter(|row| row["depth"] != 0).map(|row| row["path"].as_str().unwrap()).collect();
    let expected = [
        "Shape.Width",
        "Inner.ID",
        "Inner.Parts",
        "Children[0]",
        "Children[1]",
        "Children[1].ID",
        "Children[1].Parts",
        "Groups[0]",
        "Groups[1]",
    ];
    assert_eq!(paths, expected);
    assert_eq!(row(&rows, "Children[1].ID")["depth"], 2);
    // The property has no public setter, but what is inside has
    assert_eq!(row(&rows, "Groups[1]")["readOnly"], false);
    assert_eq!(row(&rows, "Inner.ID")["readOnly"], false);
}

#[test]
fn groups_that_start_open_and_long_lists() {
    let object = Everything { numbers: (0..250).collect(), ..Everything::default() };
    let words = Localization::default();
    let rows = |open: &[&str]| {
        let open: Vec<_> = open.iter().map(|path| path.to_string()).collect();
        rows_of(&object, &RowOptions { starts_open: true, ..RowOptions::new(&words, &open) })
    };
    let has = |rows: &[PropertyRow], path: &str| rows.iter().any(|row| row.path == path);
    let start = rows(&[]);
    assert!(has(&start, "Inner.Parts[2]") && has(&start, "Children[0].ID") && !has(&start, "Numbers[0-99]"));
    let toggled = rows(&["Inner", "Numbers", "Numbers[200-249]"]);
    assert!(!has(&toggled, "Inner.ID") && has(&toggled, "Numbers[0-99]") && !has(&toggled, "Numbers[0]"));
    assert_eq!(toggled.iter().filter(|row| row.path.starts_with("Numbers[2") && row.depth == 2).count(), 50);
    let part = toggled.iter().find(|row| row.path == "Numbers[200-249]").unwrap();
    assert_eq!((part.label.as_str(), part.children), ("200 - 249", 50));
}

#[derive(Debug, Clone, Default)]
struct Lights {
    probes: Vec<i32>,
    others: Vec<i32>,
}

fields! {
    Lights as "Test.Lights" { probes "Probes" [MsbCollapsedList], others "Others" }
}

#[test]
fn a_list_can_be_closed_from_the_start() {
    let object = Lights { probes: vec![1], others: vec![2] };
    let words = Localization::default();
    let paths = |open: &[String]| {
        let rows = rows_of(&object, &RowOptions { starts_open: true, ..RowOptions::new(&words, open) });
        rows.into_iter().map(|row| row.path).collect::<Vec<_>>()
    };
    assert_eq!(paths(&[]), ["Probes", "Others", "Others[0]"]);
    assert_eq!(paths(&["Probes".to_owned()]), ["Probes", "Probes[0]", "Others", "Others[0]"]);
}

#[test]
fn an_object_is_replaced_by_one_of_another_type() {
    let world = World::new();
    let first = world.object(0).shape;
    let other = if matches!(first, Shape::Point {}) { "Box" } else { "Point" };
    let own = if other == "Box" { "Point" } else { "Box" };
    // It is of that type already
    world.set(&[0], "Shape", &[own]).unwrap();
    assert_eq!(world.undo_steps(), 0);
    world.set(&[0], "Shape", &[other]).unwrap();
    assert_ne!(world.object(0).shape, first);
    assert_eq!(world.set(&[0], "Shape", &["Sphere"]).unwrap_err().code, ErrorCode::Invalid);
    world.call("edit/undo", json!({ "editor": "test", "view": 0 })).unwrap();
    assert_eq!(world.object(0).shape, first);
}

#[test]
fn every_value_reads_its_own_text() {
    let world = World::new();
    let rows = world.rows(&[0], &["Inner", "Inner.Parts", "Shape", "Children", "Numbers", "Groups"]);
    let mut count = 0;
    for row in rows.iter().filter(|row| row["readOnly"] == false && row["widget"]["kind"] != "Group") {
        if row["widget"]["kind"] == "List" || row["path"] == "Name" {
            continue;
        }
        let edit = json!({ "kind": "Set", "path": row["path"], "text": row["cells"][0]["text"] });
        assert_eq!(world.send("props/edit", &[0], edit).unwrap(), Json::Null, "{}", row["path"]);
        count += 1;
    }
    assert!(count > 25);
    assert_eq!(world.undo_steps(), 0);
    // The NaN keeps its bits when another part of the vector changes
    world.set(&[0], "Three", &["5", "NaN", "0"]).unwrap();
    let set = json!({ "kind": "Set", "path": "Three", "text": ["6", null, null] });
    world.send("props/edit", &[1], set).unwrap();
    assert_eq!(world.object(1).three.y.to_bits(), 0x7FC0_0001);
    assert_eq!(world.object(1).three.x, 6.0);
}

#[test]
fn a_comma_is_a_decimal_point() {
    let world = World::new();
    world.set(&[0], "Float", &["1,5"]).unwrap();
    world.set(&[0], "Double", &["-0,25"]).unwrap();
    world.set(&[0], "Two", &["2,5", "3.5"]).unwrap();
    let object = world.object(0);
    assert_eq!((object.float, object.double, object.two.x, object.two.y), (1.5, -0.25, 2.5, 3.5));
    for text in ["1,000.5", "1,000,000", "1.000,5"] {
        assert_eq!(world.set(&[0], "Float", &[text]).unwrap_err().code, ErrorCode::Invalid, "{text}");
    }
}

#[test]
fn a_set_value_is_one_step_that_can_be_undone() {
    let world = World::new();
    world.set(&[0], "Children[1].ID", &["99"]).unwrap();
    world.set(&[0], "Color", &["9", "9", "9", "9"]).unwrap();
    world.set(&[0], "PlainColor", &["9", "9", "9"]).unwrap();
    world.set(&[0], "Mask", &["1,2,3,0xff"]).unwrap();
    world.set(&[0], "Kind", &["First"]).unwrap();
    let object = world.object(0);
    assert_eq!((object.children[1].id, object.color.a, object.plain_color.a), (99, 9, 4));
    assert_eq!((object.mask, object.kind), ([1, 2, 3, 255], Kind::FIRST));
    assert_eq!(world.undo_steps(), 5);
    let rows = world.rows(&[0], &["Children", "Children[1]"]);
    assert_eq!(row(&rows, "Children[1].ID")["cells"][0]["differs"], true);
    assert_eq!(row(&rows, "Children")["cells"][0]["differs"], true);
    assert_eq!(
        row(&rows, "Children[1].ID")["cells"][1],
        json!({ "text": ["2"], "mixed": false, "differs": false, "conflict": false })
    );

    world.send("props/edit", &[0], json!({ "kind": "Revert", "path": "Children" })).unwrap();
    assert_eq!(world.object(0).children, Everything::default().children);
    for _ in 0..6 {
        world.call("edit/undo", json!({ "editor": "test", "view": 0 })).unwrap();
    }
    let (now, before) = (world.object(0), Everything::default());
    assert_eq!(format!("{now:?}"), format!("{before:?}"));
}

#[test]
fn wrong_text_says_why_and_changes_nothing() {
    let world = World::new();
    let shared = &world.host.shared;
    let folder = std::env::temp_dir().join(format!("sb-core-props-{}", std::process::id()));
    sb_settings::settings::load_from(shared, &folder);
    let _ = std::fs::remove_dir_all(&folder);
    let before = format!("{:?}", world.object(0));
    for (path, text, message) in [
        ("Byte", vec!["300"], "\"300\" isn't a whole number from 0 to 255."),
        ("Byte", vec!["1.5"], "\"1.5\" isn't a whole number from 0 to 255."),
        ("Long", vec!["x"], "\"x\" isn't a whole number from -9223372036854775808 to 9223372036854775807."),
        ("Float", vec!["1e39"], "\"1e39\" isn't a number that fits in this field."),
        ("Two", vec!["1", "x"], "\"x\" isn't a number that fits in this field."),
        ("Color", vec!["1", "256", "1", "1"], "\"256\" isn't a whole number from 0 to 255."),
        ("Flag", vec!["2"], "\"2\" is neither True nor False."),
        ("Kind", vec!["Third"], "\"Third\" isn't one of the options, nor a number that fits in this field."),
        ("Mask", vec!["1 2 3"], "\"1 2 3\" isn't 4 bytes in hexadecimal, such as 00 FF 1A."),
        ("Blob", vec!["1 2 é"], "\"1 2 é\" isn't a list of bytes in hexadecimal, such as 00 FF 1A."),
        ("Version", vec!["4"], "This field can't be edited."),
        ("Children[7].ID", vec!["4"], "There is no field Children[7].ID any more."),
        ("Nothing", vec!["4"], "There is no field Nothing any more."),
        ("Numbers[0-99]", vec!["4"], "There is no field Numbers[0-99] any more."),
    ] {
        assert_eq!(world.set(&[0], path, &text).unwrap_err().message, message, "{path}");
    }
    for (path, text) in [("Two", vec!["1", "2", "3"]), ("Two", vec![]), ("Int", vec!["1", "2"]), ("Shape", vec!["1"])] {
        assert_eq!(world.set(&[0], path, &text).unwrap_err().code, ErrorCode::Invalid, "{path}");
    }
    assert_eq!(world.set(&[], "Int", &["1"]).unwrap_err().code, ErrorCode::Invalid);
    assert_eq!(format!("{:?}", world.object(0)), before);
    assert_eq!(world.undo_steps(), 0);
}

#[test]
fn several_objects_are_one_step() {
    let world = World::new();
    world.set(&[1], "Two", &["8", "9"]).unwrap();
    world.set(&[1], "Children[1].ID", &["50"]).unwrap();
    let rows = world.rows(&[0, 1], &[]);
    assert_eq!(
        row(&rows, "Two")["cells"][0],
        json!({ "text": ["1", "2.5"], "mixed": true, "differs": false, "conflict": false })
    );
    assert_eq!(row(&rows, "Children")["cells"][0]["mixed"], true);
    assert_eq!(row(&rows, "Int")["cells"][0]["mixed"], false);
    let steps = world.undo_steps();
    world.send("props/edit", &[0, 1], json!({ "kind": "Set", "path": "Two", "text": [null, "7"] })).unwrap();
    assert_eq!((world.object(0).two, world.object(1).two), (Vector2::new(1.0, 7.0), Vector2::new(8.0, 7.0)));
    assert_eq!(world.undo_steps(), steps + 1);
    // An object that can't take the edit stops it for all
    world.send("props/edit", &[1], json!({ "kind": "Remove", "path": "Numbers", "index": 1 })).unwrap();
    assert!(world.set(&[0, 1], "Numbers[1]", &["5"]).is_err());
    assert_eq!(world.object(0).numbers, [10, 20]);
}

#[test]
fn a_drag_counts_from_its_start() {
    let world = World::new();
    let step = |command: &str, path: &str, part: u32, steps: f64| {
        world.send(command, &[0, 1], json!({ "kind": "Step", "path": path, "part": part, "steps": steps }))
    };
    for steps in [1.0, 5.0, 2.0] {
        step("props/live", "Float", 0, steps).unwrap();
    }
    assert_eq!(world.object(0).float, 0.3);
    assert_eq!(world.undo_steps(), 0);
    step("props/edit", "Float", 0, 2.0).unwrap();
    assert_eq!((world.object(0).float, world.object(1).float, world.undo_steps()), (0.3, 0.3, 1));
    // Back where it was: what was live is taken back, and there is no step
    step("props/live", "Float", 0, 9.0).unwrap();
    assert_eq!(step("props/edit", "Float", 0, 0.0).unwrap(), Json::Null);
    assert_eq!((world.object(0).float, world.undo_steps()), (0.3, 1));
    // The end of the range
    step("props/edit", "Byte", 0, -1e300).unwrap();
    step("props/edit", "ULong", 0, 1e300).unwrap();
    step("props/edit", "Turn", 3, -100.0).unwrap();
    step("props/edit", "Three", 2, 3.0).unwrap();
    let object = world.object(0);
    assert_eq!((object.byte, object.ulong, object.turn.w, object.three.z), (0, u64::MAX, 0.0, 0.3));
    assert!(step("props/edit", "Float", 0, 1e300).is_err());
    assert!(step("props/edit", "Three", 1, 1.0).is_err());
    assert!(step("props/edit", "Three", 3, 1.0).is_err());
    assert!(step("props/edit", "Text", 0, 1.0).is_err());
    assert!(step("props/edit", "Kind", 0, 1.0).is_err());
}

#[test]
fn a_cancelled_live_value_is_gone() {
    let world = World::new();
    world.send("props/live", &[0], json!({ "kind": "Set", "path": "Int", "text": ["44"] })).unwrap();
    assert_eq!(world.object(0).int, 44);
    world.call("live/cancel", json!({ "editor": "test", "view": 0 })).unwrap();
    assert_eq!(world.object(0).int, -5);
    // The value it had is no edit, whatever was shown
    world.send("props/live", &[0], json!({ "kind": "Set", "path": "Int", "text": ["44"] })).unwrap();
    assert_eq!(world.set(&[0], "Int", &["-5"]).unwrap(), Json::Null);
    assert_eq!((world.object(0).int, world.undo_steps()), (-5, 0));
}

#[test]
fn an_object_that_is_there_twice_is_edited_once() {
    let world = World::new();
    world.set(&[0, 0], "Int", &["7"]).unwrap();
    world.send("props/edit", &[0, 1, 0], json!({ "kind": "Insert", "path": "Numbers", "index": 0 })).unwrap();
    assert_eq!((world.object(0).int, world.object(0).numbers.len()), (7, 3));
    for _ in 0..2 {
        world.call("edit/undo", json!({ "editor": "test", "view": 0 })).unwrap();
    }
    assert_eq!(format!("{:?}", world.object(0)), format!("{:?}", Everything::default()));
}

#[test]
fn lists_grow_and_shrink() {
    let world = World::new();
    let edit = |kind: &str, path: &str, index: u32| {
        world.send("props/edit", &[0], json!({ "kind": kind, "path": path, "index": index }))
    };
    edit("Insert", "Children", 2).unwrap();
    edit("Insert", "Numbers", 0).unwrap();
    edit("Remove", "Children", 0).unwrap();
    let object = world.object(0);
    assert_eq!(object.children.iter().map(|child| child.id).collect::<Vec<_>>(), [2, 0]);
    assert_eq!(object.numbers, [0, 10, 20]);
    assert_eq!(edit("Remove", "Children", 2).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(edit("Insert", "Children", 3).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(edit("Insert", "Groups", 0).unwrap_err().code, ErrorCode::Refused);
    assert_eq!(edit("Insert", "Int", 0).unwrap_err().code, ErrorCode::Refused);
    let history = json!({ "editor": "test", "view": 0 });
    for name in ["edit/undo", "edit/undo", "edit/undo", "edit/redo", "edit/redo", "edit/redo"] {
        world.call(name, history.clone()).unwrap();
    }
    assert_eq!(format!("{:?}", world.object(0)), format!("{object:?}"));
}

#[test]
fn changes_undo_and_redo() {
    let world = World::new();
    let target = Target { source: "test/object".to_owned(), objects: world.ids.clone(), view: None };
    let path = || "Children".to_owned();
    for edit in [
        PropertyEdit::Remove { path: path(), index: 0 },
        PropertyEdit::insert(path(), 1),
        PropertyEdit::Set { path: "Text".to_owned(), text: vec![Some("new".to_owned())] },
        PropertyEdit::Step { path: "Double".to_owned(), part: 0, steps: 3.0 },
    ] {
        let run = |project: &mut Project| {
            let action = Provider.action(project, &target, &edit)?.unwrap();
            assert_undo(project, HISTORY, action, |project| {
                format!("{:?}", project.parts.get::<Objects>().unwrap().objects)
            });
            Ok(())
        };
        world.host.edit_project(world.project, run).unwrap();
    }
}

#[test]
fn what_is_gone_is_not_found() {
    let world = World::new();
    let rows = |source: &str, id: u32| {
        world.call("props/rows", json!({ "target": { "source": source, "objects": [id] }, "open": [] }))
    };
    assert_eq!(rows("test/object", 9999).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(rows("test/other", world.ids[0]).unwrap_err().code, ErrorCode::NotFound);
    let options = world.call("props/options", json!({ "source": "test/object", "name": "sounds" })).unwrap();
    assert_eq!(options, json!([{ "value": "1", "label": "sounds" }]));
}

#[test]
fn conflicts_as_in_the_field_window() {
    use sb_core::props::Cells;
    use sb_fields::Value::I32;
    let make = |edited: i32, vanilla: Option<i32>, others: &[i32], compared: Option<i32>| {
        let mut columns: Vec<_> = others.iter().map(|&other| (ColumnKind::Other, Some(I32(other)))).collect();
        columns.push((ColumnKind::Compared, compared.map(I32)));
        Cells { edited: &[Some(I32(edited))], vanilla: vanilla.map(I32).as_ref(), columns: &columns }.make()
    };
    let flags = |cells: Vec<Cell>| (cells[0].conflict, cells.iter().map(|cell| cell.differs).collect::<Vec<_>>());
    assert_eq!(flags(make(1, Some(1), &[1], Some(1))), (false, vec![false, false, false]));
    assert_eq!(flags(make(2, Some(1), &[1], Some(1))), (false, vec![true, false, true]));
    assert_eq!(flags(make(2, Some(1), &[2], Some(2))), (false, vec![true, true, false]));
    assert_eq!(flags(make(2, Some(1), &[3], None)), (true, vec![true, true, false]));
    assert_eq!(flags(make(1, Some(1), &[3], None)), (false, vec![false, true, false]));
    assert_eq!(flags(make(1, Some(1), &[3, 4], None)), (true, vec![false, true, true, false]));
    assert_eq!(flags(make(2, None, &[3, 4], None)), (false, vec![false, false, false, false]));
    assert_eq!(make(1, None, &[], None)[1].text, Vec::<String>::new());
}

struct Editorial;
impl Editor for Editorial {
    fn id(&self) -> &'static str {
        "test"
    }
    fn available(&self, _: &Descriptor) -> Availability {
        Availability::Available
    }
    fn refuse(&self, _: &Project, _: HistoryId) -> Option<String> {
        Some("being saved".to_owned())
    }
}

#[test]
fn an_editor_can_refuse() {
    let mut registry = Registry::default();
    registry.module("sb-core/props", props::register);
    registry.provider("test/object", Arc::new(Provider));
    registry.editor(Arc::new(Editorial));
    let host = Host::new(Shared::default(), registry);
    let project = host
        .add_project(|project| {
            let doc = project.open_doc(DocKey::new("test", "file"), UnsavedRule::Differs)?;
            project.parts.insert(Objects { doc, objects: [(1, Everything::default())].into() });
            Ok(())
        })
        .unwrap();
    let args = json!({
        "target": { "source": "test/object", "objects": [1] }, "history": { "editor": "test", "view": 0 },
        "edit": { "kind": "Set", "path": "Int", "text": ["1"] },
    });
    let error = host.call(Call { name: "props/edit".to_owned(), project: Some(project), args }).unwrap_err();
    assert_eq!((error.code, error.message.as_str()), (ErrorCode::Refused, "being saved"));
}

impl Default for Shape {
    fn default() -> Self {
        Self::Point {}
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Shapes {
    shapes: Vec<Shape>,
    many: Vec<i32>,
}

fields! {
    Shapes as "Test.Shapes" { shapes "Shapes", many "Many" }
}

#[test]
fn an_entry_can_be_of_several_kinds() {
    let words = Localization::default();
    let mut object = Shapes::default();
    let rows = |object: &Shapes| rows_of(object, &RowOptions { starts_open: true, ..RowOptions::new(&words, &[]) });
    let entries = vec!["Point".to_owned(), "Box".to_owned()];
    assert_eq!(rows(&object)[0].widget, Widget::List { resizable: true, entries });
    assert_eq!(rows(&object)[1].widget, Widget::list(true));

    let mut add = |entry: Option<&str>| {
        let edit = PropertyEdit::Insert { path: "Shapes".into(), index: 0, entry: entry.map(str::to_owned) };
        let mut change = FieldChange::of(&object, &edit, None, &words)?.unwrap();
        change.swap(&mut object)?;
        Ok::<_, AppError>(object.shapes.clone())
    };
    assert!(matches!(add(Some("Box")).unwrap()[..], [Shape::Box { .. }]));
    assert!(matches!(add(None).unwrap()[..], [Shape::Point { .. }, Shape::Box { .. }]), "the default one");
    assert_eq!(add(Some("Sphere")).unwrap_err().code, ErrorCode::NotFound);
    let edit = PropertyEdit::Insert { path: "Many".into(), index: 0, entry: Some("Box".into()) };
    assert_eq!(FieldChange::of(&object, &edit, None, &words).unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn a_provider_can_change_and_leave_out_rows() {
    let words = Localization::default();
    let object = Shapes { shapes: vec![Shape::default()], many: vec![4, 5] };
    let each = |of: &FieldOfRow, row: &mut PropertyRow| {
        let owner = of.owner.object_type();
        row.help = format!("{}.{} {} {:?} {:?}", owner.name, of.field.name, of.ty, of.index, of.value);
    };
    let options = RowOptions { starts_open: true, each: Some(&each), ..RowOptions::new(&words, &[]) };
    let helps: Vec<_> = rows_of(&object, &options).into_iter().map(|row| row.help).collect();
    assert_eq!(helps[0], "Test.Shapes.Shapes List<Test.Shape> None None");
    assert_eq!(helps[1], "Test.Shapes.Shapes Test.Shape Some(0) None");
    assert_eq!(helps.last().unwrap(), "Test.Shapes.Many int Some(1) Some(I32(5))");
    let hidden = |_: &dyn Object, field: &FieldDesc| field.name == "Shapes";
    let rows = rows_of(&object, &RowOptions { hidden: Some(&hidden), ..options });
    assert_eq!(rows.iter().map(|row| &*row.path).collect::<Vec<_>>(), ["Many", "Many[0]", "Many[1]"]);
}

#[test]
fn long_lists_are_compared_by_their_length() {
    let words = Localization::default();
    let with = |last: i32, count: i32| Shapes { many: (1..count).chain([last]).collect(), ..Shapes::default() };
    let is_mixed = |a: &Shapes, b: &Shapes| {
        let rows = rows_of(a, &RowOptions { others: &[b], ..RowOptions::new(&words, &[]) });
        rows[1].cells[0].mixed
    };
    assert!(is_mixed(&with(1, 3), &with(2, 3)) && is_mixed(&with(1, 300), &with(1, 301)));
    assert!(!is_mixed(&with(1, 3), &with(1, 3)) && !is_mixed(&with(1, 300), &with(2, 300)));
}
