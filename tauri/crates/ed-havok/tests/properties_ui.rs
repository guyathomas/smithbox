//! The properties of what is selected in a Havok file, as the page uses them, with the files of `tests/bank.rs`.

mod common;

use common::*;
use sb_contract::*;
use sb_edit::Edit;
use sb_havok::{profile, HavokDocument, ObjectId, Record, Value as HavokValue};
use sb_io::Vector4;
use serde_json::{json, Value};

#[test]
fn the_page_has_the_types_of_the_commands() {
    assert_bindings("ed-havok/properties_ui", ed_havok::properties_ui::register);
}

/// The properties of what is selected in a view.
struct Page {
    world: World,
    editor: &'static str,
    target: Value,
}

impl Page {
    /// A view with the graph that the enemies share, as the project has it.
    fn new() -> Self {
        let world = World::of(ProjectType::ER, &elden_ring());
        world.navigate("behavior", &["select", "c2010", "c9997.hkx"]).unwrap();
        world.follow("behavior").unwrap();
        // All objects of the file in one tree
        world.call::<()>("behavior/contents", json!({ "view": 0, "contents": "Objects" })).unwrap();
        Self::of(world, "behavior")
    }

    /// A file of a character that has these objects.
    fn with(add: impl FnOnce(&mut HavokDocument) -> Vec<ObjectId>) -> Self {
        let mut document = HavokDocument::read(&sample("er_odd.hkx"), &profile::ER, None).unwrap();
        for id in add(&mut document) {
            let mut variant = document.objects.new_record("hkRootLevelContainer::NamedVariant").unwrap();
            variant.set("name", "Test").unwrap();
            variant.set("variant", id).unwrap();
            let root = document.root;
            document.objects[root].list_mut::<Record>("namedVariants").unwrap().insert(0, variant);
        }
        let file = [(r"chr\c2010\c2010.hkx", &*document.write().unwrap())];
        let world = World::of(ProjectType::ER, &Files::from([("game/chr/c2010.chrbnd.dcx".to_owned(), binder(&file))]));
        world.open("Character", "c2010", Some("c2010"));
        Self::of(world, "hkx")
    }

    fn of(world: World, editor: &'static str) -> Self {
        let mut page = Self { world, editor, target: Value::Null };
        page.target = page.info()["target"].clone();
        page
    }

    fn view(&self) -> Value {
        json!({ "editor": self.editor, "view": 0 })
    }

    fn info(&self) -> Value {
        self.world.call("havok/properties/info", self.view()).unwrap()
    }

    fn load(&self) {
        self.world.task::<()>("havok/properties/load", self.view()).unwrap();
    }

    fn select(&mut self, name: &str) {
        let list = json!({ "editor": self.editor, "view": 0, "text": name });
        self.world.select("havok/outline", list, name, "Replace");
        self.target = self.info()["target"].clone();
    }

    fn search(&self, text: &str) {
        let args = json!({ "editor": self.editor, "view": 0, "text": text, "exact": false });
        self.world.call::<()>("havok/properties/search", args).unwrap();
    }

    fn rows(&self, open: &[&str]) -> Vec<Value> {
        let rows: Value = self.world.call("props/rows", json!({ "target": self.target, "open": open })).unwrap();
        rows["rows"].as_array().unwrap().clone()
    }

    fn paths(&self, open: &[&str]) -> Vec<String> {
        self.rows(open).iter().map(|row| row["path"].as_str().unwrap().to_owned()).collect()
    }

    fn row(&self, path: &str) -> Value {
        // Everything that it is in is opened
        let ends = path.char_indices().filter(|(_, c)| matches!(c, '.' | '['));
        let open: Vec<_> = ends.map(|(at, _)| &path[..at]).collect();
        let rows = self.rows(&open);
        let found = rows.iter().find(|row| row["path"] == path);
        found.unwrap_or_else(|| panic!("no {path} in {:?}", self.paths(&open))).clone()
    }

    fn text(&self, path: &str) -> Value {
        self.row(path)["cells"][0]["text"].clone()
    }

    /// What is beside a value, without its type, which comes first.
    fn beside(&self, path: &str) -> Vec<Value> {
        self.row(path)["decorations"].as_array().unwrap()[1..].to_vec()
    }

    fn edit(&self, edit: Value) -> Result<Value> {
        let history = json!({ "editor": self.editor, "view": 0 });
        self.world.call("props/edit", json!({ "target": self.target, "history": history, "edit": edit }))
    }

    fn set(&self, path: &str, text: Value) -> Result<Value> {
        self.edit(json!({ "kind": "Set", "path": path, "text": text }))
    }

    fn undo(&self) {
        let history = HistoryId { editor: self.editor, view: 0 };
        self.world.host.edit_project(self.world.id, |project| project.undo(history).map(drop)).unwrap();
    }
}

fn texts(decorations: &[Value]) -> Vec<&str> {
    decorations.iter().filter_map(|d| d["text"].as_str().or(d["data"]["text"].as_str())).collect()
}

#[test]
fn a_clip_has_its_fields_and_what_they_refer_to() {
    let mut page = Page::new();
    let info = page.info();
    assert_eq!(
        (&info["class"], &info["binder"], &info["file"]),
        (&json!("hkRootLevelContainer"), &json!("c2010"), &json!("c9997.hkx"))
    );
    assert_eq!(page.paths(&[]), ["m_namedVariants"], "the whole file, until something is selected");

    page.select("a000_000000");
    assert_eq!(page.info()["class"], "hkbClipGenerator");
    let rows = page.rows(&[]);
    assert_eq!(
        (&rows[0]["path"], &rows[1]["label"], &rows[1]["name"]),
        (&json!("#name"), &json!("m_animationName"), &json!("m_animationName"))
    );
    assert_eq!(rows[0]["widget"]["data"]["object"], "a000_000000");
    assert!(!page.paths(&[]).iter().any(|path| path.contains("variableBindingSet")), "null isn't shown");
    let flags = page.row("m_flags");
    assert_eq!(flags["widget"]["kind"], "Flags");
    assert_eq!(flags["widget"]["options"]["Inline"][2], json!({ "value": "4", "label": "FLAG_MIRROR" }));
    assert_eq!(page.row("m_mode")["widget"]["kind"], "Enum");
    let id = page.beside("m_animationInternalId");
    assert_eq!(id[0], json!({ "kind": "Custom", "name": "havok/free-id", "data": { "free": 18 } }));
    assert_eq!(id[1]["text"], "a000_000000", "the file of the animation with this number");

    // Community names, and the column with the types
    page.world.set(|all| {
        all.havok_editor.HavokEditor_Properties_Display_Community_Names = true;
        all.havok_editor.HavokEditor_Properties_Display_Type_Column = true;
    });
    let name = page.row("m_animationName");
    assert_ne!(name["label"], "m_animationName");
    assert_eq!(name["decorations"][0]["data"]["shown"], true);
}

#[test]
fn animations_are_those_of_the_character() {
    let mut page = Page::new();
    page.select("a000_000000");
    assert_eq!(texts(&page.beside("m_animationName")), ["Reading the animations of c2010..."]);
    assert!(page.info()["unread"].is_number());
    page.load();
    assert!(page.info()["unread"].is_null());
    assert_eq!(texts(&page.beside("m_animationName")), ["No time act entry", "No animation file"]);
    page.set("m_animationName", json!(["idle"])).unwrap();
    assert_eq!(texts(&page.beside("m_animationName")), ["Not an animation name (aXXX_YYYYYY)"]);
    page.select("Idle_CMSG");
    assert_eq!(
        texts(&page.beside("m_animId")),
        ["Bound to Character Property: IsHuman", "No time act entry has this ID"]
    );
}

#[test]
fn numbers_have_the_names_that_they_stand_for() {
    let mut page = Page::new();
    page.select("Root_SM");
    let index = |path: &str| page.beside(path)[0]["data"].clone();
    let start = index("m_startStateId");
    assert_eq!((&start["text"], &start["tone"]), (&json!("Locomotion"), &json!("name")));
    let options = |of: &Value| -> Vec<Value> {
        page.world.call("props/options", json!({ "source": "havok/object", "name": of["options"] })).unwrap()
    };
    assert_eq!(options(&start)[0], json!({ "value": "0", "label": "0: Locomotion" }));
    let event = index("m_returnToPreviousStateEventId");
    assert_eq!(event["text"], "W_Turn");
    let events = options(&event);
    assert_eq!((&events[0]["value"], &events[5]["label"]), (&json!("-1"), &json!("4: W_Turn")));
    assert_eq!(index("m_randomTransitionEventId")["tone"], "none");

    page.set("m_startStateId", json!(["77"])).unwrap();
    let start = index("m_startStateId");
    assert_eq!((&start["text"], &start["tone"]), (&json!("Missing State (77)"), &json!("missing")));

    // Fields that a binding sets, also in a list of the object with the binding
    page.select("LookAt");
    assert_eq!(texts(&page.beside("m_enable")), ["Bound to Variable: LockOn"]);
    assert_eq!(texts(&page.beside("m_twistParam[0].m_onGain")), ["Bound to Variable: TwistGain"]);
    page.select("Idle_CMSG");
    let bound = page.beside("m_variableBindingSet.m_bindings[0].m_variableIndex");
    assert_eq!(bound[0]["data"]["role"], "Character Property");
}

#[test]
fn values_are_edited() {
    let mut page = Page::new();
    page.select("a000_000000");
    assert!(page.set("m_playbackSpeed", json!(["1"])).unwrap().is_null(), "nothing changes");
    page.set("m_playbackSpeed", json!(["1,5"])).unwrap();
    assert_eq!(page.text("m_playbackSpeed"), json!(["1.5"]));
    assert_eq!(page.info()["isUnsaved"], true);
    page.edit(json!({ "kind": "Step", "path": "m_playbackSpeed", "part": 0, "steps": 2.0 })).unwrap();
    assert_eq!(page.text("m_playbackSpeed"), json!(["1.7"]));
    page.set("m_flags", json!(["5"])).unwrap();
    page.set("m_mode", json!(["MODE_LOOPING"])).unwrap();
    page.set("m_name", json!(["idle"])).unwrap();
    assert_eq!((page.text("m_flags"), page.text("m_mode")), (json!(["5"]), json!(["MODE_LOOPING"])));
    for (path, text) in [("m_animationInternalId", "40000"), ("m_playbackSpeed", "fast"), ("m_mode", "SIDEWAYS")] {
        assert_eq!(page.set(path, json!([text])).unwrap_err().code, ErrorCode::Invalid, "{path}");
    }
    assert_eq!(page.set("m_nothing", json!(["1"])).unwrap_err().code, ErrorCode::NotFound);
    for _ in 0..5 {
        page.undo();
    }
    assert_eq!((page.text("m_name"), page.text("m_playbackSpeed")), (json!(["a000_000000"]), json!(["1"])));

    page.select("Twist");
    let axis = page.row("m_axisOfRotation");
    assert_eq!(axis["widget"]["labels"], json!(["X", "Y", "Z", "W"]));
    page.set("m_axisOfRotation", json!([null, "2", null, null])).unwrap();
    assert_eq!(page.text("m_axisOfRotation"), json!(["0", "2", "0", "0"]));
}

#[test]
fn changes_are_marked_and_can_be_taken_back() {
    let mut page = Page::new();
    page.select("a000_000000");
    let differs = |path: &str| page.row(path)["cells"][0]["differs"].clone();
    page.set("m_playbackSpeed", json!(["3"])).unwrap();
    assert_eq!(differs("m_playbackSpeed"), false, "the game's file isn't read yet");
    page.load();
    assert_eq!((differs("m_playbackSpeed"), differs("m_startTime")), (json!(true), json!(false)));
    page.edit(json!({ "kind": "Revert", "path": "m_playbackSpeed" })).unwrap();
    assert_eq!((page.text("m_playbackSpeed"), differs("m_playbackSpeed")), (json!(["1"]), json!(false)));

    // A list that leads to objects isn't put back: those are in the game's file
    page.select("Pick");
    let list = |path: &str| {
        let row = page.row(path);
        (row["cells"][0]["text"][0].clone(), row["cells"][0]["differs"].clone(), row["readOnly"].clone())
    };
    page.edit(json!({ "kind": "Remove", "path": "m_generators", "index": 0 })).unwrap();
    assert_eq!(list("m_generators"), (json!("1"), json!(true), json!(true)));
    let refused = page.edit(json!({ "kind": "Revert", "path": "m_generators" })).unwrap_err();
    assert_eq!(refused.code, ErrorCode::Refused);
    page.edit(json!({ "kind": "Insert", "path": "m_generatorPreDeleteIndex", "index": 0 })).unwrap();
    assert_eq!(list("m_generatorPreDeleteIndex"), (json!("1"), json!(true), json!(false)));
    page.edit(json!({ "kind": "Revert", "path": "m_generatorPreDeleteIndex" })).unwrap();
    assert_eq!(list("m_generatorPreDeleteIndex"), (json!("0"), json!(false), json!(true)));
}

#[test]
fn entries_are_added_to_lists() {
    let mut page = Page::new();
    page.select("Pick");
    // An hkbGenerator is abstract, so it is one like the first
    let first = page.text("m_generators[0]");
    let insert = |path: &str, index: usize| page.edit(json!({ "kind": "Insert", "path": path, "index": index }));
    insert("m_generators", 2).unwrap();
    assert_eq!((page.text("m_generators"), page.text("m_generators[2]")), (json!(["3"]), first));
    page.set("m_generators[2].m_name", json!(["Added"])).unwrap();
    assert_eq!(page.text("m_generators[2].m_name"), json!(["Added"]));
    assert_eq!(insert("m_generators", 9).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(insert("m_name", 0).unwrap_err().code, ErrorCode::Refused);
    page.undo();
    page.undo();
    assert_eq!(page.text("m_generators"), json!(["2"]));
    for _ in 0..2 {
        page.edit(json!({ "kind": "Remove", "path": "m_generators", "index": 0 })).unwrap();
    }
    let refused = insert("m_generators", 0).unwrap_err();
    assert!(refused.message.starts_with("hkbGenerator is an abstract type"), "{refused}");

    // Records with default values
    page.select("Idle_CMSG");
    let bindings = "m_variableBindingSet.m_bindings";
    page.edit(json!({ "kind": "Insert", "path": bindings, "index": 0 })).unwrap();
    assert_eq!(page.text(bindings), json!(["3"]));
    assert_eq!(page.text(&format!("{bindings}[1].m_memberPath")), json!(["animId"]));
}

#[test]
fn a_search_shows_what_it_finds_with_what_it_is_in() {
    let mut page = Page::new();
    page.select("Idle_CMSG");
    page.search("memberpath");
    let at = "m_variableBindingSet.m_bindings";
    let found = page.paths(&[]);
    let own: Vec<_> = found.iter().filter(|path| path.starts_with("m_variable")).map(String::as_str).collect();
    let binding = |index: usize| [format!("{at}[{index}]"), format!("{at}[{index}].m_memberPath")];
    let [first, second] = [binding(0), binding(1)];
    assert_eq!(own, ["m_variableBindingSet", at, &first[0], &first[1], &second[0], &second[1]]);
    // What is closed stays, so that it can be opened again
    assert!(page.paths(&[at]).contains(&at.to_owned()) && !page.paths(&[at]).contains(&first[0]));
    page.search("val:animid");
    let found: Vec<_> = page.paths(&[]).into_iter().filter(|path| path.starts_with("m_variable")).collect();
    assert_eq!(found, ["m_variableBindingSet", at, &first[0], &first[1]]);
    // A field that is found by its own name has all that is in it
    page.search("variableBindingSet");
    let found = page.paths(&["m_variableBindingSet"]);
    assert!(
        found.contains(&"m_variableBindingSet.m_userData".to_owned()) || found.contains(&at.to_owned()),
        "{found:?}"
    );
    page.search("");
    assert!(page.paths(&[]).contains(&"m_animId".to_owned()));
}

#[test]
fn groups_open_by_themselves_when_asked() {
    let page = Page::new();
    page.world.set(|all| all.havok_editor.HavokEditor_Properties_Auto_Open_Tree = true);
    let all = page.paths(&[]);
    assert!(all.len() > 500 && all.len() < 10_000, "{}", all.len());
    // Those that the user closed
    assert_eq!(page.paths(&["m_namedVariants"]), ["m_namedVariants"]);
}

#[test]
fn matrices_and_long_lists_have_rows_of_their_own() {
    let mut page = Page::with(|document| {
        let mut binding = document.objects.new_record("hkaMeshBinding").unwrap();
        let row = |x: f32| Vector4 { x, y: 0.0, z: 0.0, w: 0.0 };
        let matrix = HavokValue::Matrix4(Box::new([row(1.0), row(2.0), row(3.0), row(4.0)]));
        binding.set("boneFromSkinMeshTransforms", vec![matrix]).unwrap();
        let mut skeleton = document.objects.new_record("hkaSkeleton").unwrap();
        skeleton.set("name", "Bones").unwrap();
        skeleton.set("parentIndices", (0..250i16).collect::<Vec<_>>()).unwrap();
        vec![document.objects.add(binding), document.objects.add(skeleton)]
    });
    page.select("Bones");
    let list = "m_parentIndices";
    let parts: Vec<_> = page.paths(&[list]).into_iter().filter(|path| path.contains("Indices[")).collect();
    assert_eq!(parts, ["[0-99]", "[100-199]", "[200-249]"].map(|part| format!("{list}{part}")));
    let open = [list, "m_parentIndices[200-249]"];
    assert!(page.paths(&open).contains(&"m_parentIndices[249]".to_owned()));
    page.set("m_parentIndices[249]", json!(["-1"])).unwrap();
    page.search("val:-1");
    assert_eq!(page.paths(&[]).last().unwrap(), "m_parentIndices[249]");
    page.search("");

    page.target["objects"] = {
        let root = json!({ "editor": "hkx", "view": 0, "text": "hkaMeshBinding" });
        let rows = page.world.rows("havok/outline", root);
        let name = rows.last().unwrap()["cells"][0].as_str().unwrap().to_owned();
        page.select(&name);
        page.target["objects"].clone()
    };
    let matrix = "m_boneFromSkinMeshTransforms[0]";
    let row = page.rows(&["m_boneFromSkinMeshTransforms"]);
    let rows: Vec<_> =
        row.iter().filter(|row| row["path"].as_str().unwrap().starts_with(&format!("{matrix}["))).collect();
    assert_eq!(rows.len(), 4, "{:?}", page.paths(&["m_boneFromSkinMeshTransforms"]));
    page.set(&format!("{matrix}[2]"), json!([null, null, "5", null])).unwrap();
    let rows = page.rows(&["m_boneFromSkinMeshTransforms"]);
    let third = rows.iter().find(|row| row["path"] == format!("{matrix}[2]")).unwrap();
    assert_eq!(third["cells"][0]["text"], json!(["3", "0", "5", "0"]));
}

#[test]
fn objects_get_names_of_the_community() {
    let mut page = Page::new();
    page.select("a000_000000");
    let data = page.row("#name")["widget"]["data"].clone();
    let args = json!({ "file": data["file"], "object": data["object"], "name": "Standing" });
    page.world.task::<()>("havok/properties/name", args).unwrap();
    assert_eq!(page.text("#name"), json!(["Standing"]));
    assert_eq!(page.info()["isUnsaved"], false);
    let folder = page.world.folder.join("project/.smithbox/Project/HAVOK/Aliases");
    let file = std::fs::read_to_string(folder.join("Behavior-c2010-c9997.json")).unwrap();
    assert!(file.contains("Standing"), "{file}");
}
