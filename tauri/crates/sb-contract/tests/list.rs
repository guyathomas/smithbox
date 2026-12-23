use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection, SelectMode};
use sb_contract::*;
use serde_json::{json, Value};

/// Ids and names, and what is selected.
#[derive(Default)]
struct Names {
    all: Vec<(u32, String)>,
    selected: Vec<u32>,
    active: Option<u32>,
}
impl Part for Names {}

struct NameList;
impl ListSource for NameList {
    fn build(&self, project: &Project, args: &Value) -> Result<ListContent> {
        let filter = args["filter"].as_str().unwrap_or_default();
        let names = &project.parts.get::<Names>()?.all;
        let rows = names.iter().filter(|(_, name)| name.contains(filter)).map(|(id, _)| *id).collect();
        Ok(ListContent { rows, docs: vec![DocId(1)] })
    }

    fn rows(&self, project: &Project, _: &Value, ids: &[u32]) -> Result<Vec<ListRow>> {
        let names = &project.parts.get::<Names>()?.all;
        let row = |id: &u32| match names.iter().find(|(known, _)| known == id) {
            Some((id, name)) => ListRow::new(*id, vec![name.clone()]),
            None => ListRow::gone(*id),
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, _: &Value, selection: ListSelection) -> Result<()> {
        assert_eq!(selection.mode, SelectMode::Replace);
        let names = project.parts.get_mut::<Names>()?;
        (names.selected, names.active) = (selection.ids, selection.active);
        Ok(())
    }
}

struct Setup(Arc<Host>, ProjectId);

impl Setup {
    fn new() -> Self {
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        registry.list("test/names", Arc::new(NameList));
        let host = Host::new(Shared::default(), registry);
        let project = host.add_project(|project| {
            let all = ["Ash", "birch", "Beech", "cedar", "Ash 2"].map(|name| (project.new_id(), name.to_owned()));
            project.parts.insert(Names { all: all.to_vec(), ..Names::default() });
            Ok(())
        });
        Self(host, project.unwrap())
    }

    fn call(&self, name: &str, args: Value) -> Result<Value> {
        let answer = self.0.call(Call { name: name.to_owned(), project: Some(self.1), args })?;
        let Answer::Json(text) = answer else { panic!("bytes") };
        Ok(serde_json::from_str(&text).unwrap())
    }

    fn open(&self) -> Value {
        self.call("list/open", json!({ "source": "test/names", "args": {} })).unwrap()
    }
}

#[test]
fn a_window_of_a_list() {
    let t = Setup::new();
    let info = t.open();
    assert_eq!((&info["count"], &info["docs"]), (&json!(5), &json!([1])));
    let window = t.call("list/window", json!({ "list": info["list"], "first": 3, "count": 10 })).unwrap();
    assert_eq!(window["first"], 3);
    let texts: Vec<_> = window["rows"].as_array().unwrap().iter().map(|row| row["cells"][0].clone()).collect();
    assert_eq!(texts, ["cedar", "Ash 2"]);
    let beyond = t.call("list/window", json!({ "list": info["list"], "first": 9, "count": 10 })).unwrap();
    assert_eq!(beyond["rows"], json!([]));
}

#[test]
fn a_refresh_keeps_the_list_and_raises_the_version() {
    let t = Setup::new();
    let info = t.open();
    let filtered = t.call("list/refresh", json!({ "list": info["list"], "args": { "filter": "ee" } })).unwrap();
    assert_eq!((&filtered["list"], &filtered["count"]), (&info["list"], &json!(1)));
    assert!(filtered["version"].as_u64() > info["version"].as_u64());
    let again = t.call("list/refresh", json!({ "list": info["list"] })).unwrap();
    assert_eq!(again["count"], 1, "the filter stays");
    t.call("list/close", json!({ "list": info["list"] })).unwrap();
    assert_eq!(t.call("list/refresh", json!({ "list": info["list"] })).unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn typing_finds_the_next_row() {
    let t = Setup::new();
    let list = t.open()["list"].clone();
    let find =
        |text: &str, from: usize| t.call("list/find", json!({ "list": list, "text": text, "from": from })).unwrap();
    assert_eq!(find("b", 0), 1);
    assert_eq!(find("B", 2), 2);
    assert_eq!(find("ash", 1), 4);
    assert_eq!(find("b", 3), 1, "goes on from the top");
    assert_eq!(find("x", 0), Value::Null);
}

#[test]
fn selecting_rows() {
    let t = Setup::new();
    let list = t.open()["list"].clone();
    let select = |rows: Value| {
        let result = t.call("list/select", json!({ "list": list, "rows": rows, "mode": "Replace" }));
        let state = t.0.read_project(t.1, |project| {
            let names = project.parts.get::<Names>()?;
            Ok((names.selected.clone(), names.active))
        });
        result.map(|_| state.unwrap())
    };
    let id = |name: &str| {
        t.0.read_project(t.1, |p| Ok(p.parts.get::<Names>()?.all.iter().find(|n| n.1 == name).unwrap().0)).unwrap()
    };
    let (birch, cedar) = (id("birch"), id("cedar"));
    assert_eq!(select(json!({ "kind": "One", "id": cedar })).unwrap(), (vec![cedar], Some(cedar)));
    let range = select(json!({ "kind": "Range", "from": cedar, "to": birch })).unwrap();
    assert_eq!(range, (vec![birch, id("Beech"), cedar], Some(birch)));
    // Where it began can be gone
    let range = select(json!({ "kind": "Range", "from": 999, "to": birch })).unwrap();
    assert_eq!(range, (vec![birch], Some(birch)));
    assert_eq!(select(json!({ "kind": "All" })).unwrap().0.len(), 5);
    assert_eq!(select(json!({ "kind": "Nothing" })).unwrap(), (vec![], None));
    assert_eq!(select(json!({ "kind": "One", "id": 999 })).unwrap_err().code, ErrorCode::NotFound);
}

/// While it is refreshed the page closes it.
#[derive(Default)]
struct ClosedMeanwhile(std::sync::Mutex<Option<(std::sync::Weak<Host>, u64)>>);
impl ListSource for ClosedMeanwhile {
    fn build(&self, project: &Project, _: &Value) -> Result<ListContent> {
        if let Some((host, list)) = self.0.lock().unwrap().take() {
            let (host, project) = (host.upgrade().unwrap(), Some(project.id));
            let call = Call { name: "list/close".to_owned(), project, args: json!({ "list": list }) };
            std::thread::spawn(move || host.call(call)).join().unwrap().unwrap();
        }
        Ok(ListContent::default())
    }

    fn rows(&self, _: &Project, _: &Value, _: &[u32]) -> Result<Vec<ListRow>> {
        Ok(Vec::new())
    }
}

#[test]
fn a_refresh_does_not_bring_back_a_closed_list() {
    let source = Arc::new(ClosedMeanwhile::default());
    let mut registry = Registry::default();
    sb_contract::register(&mut registry);
    registry.list("test/closed", source.clone());
    let host = Host::new(Shared::default(), registry);
    let project = host.add_project(|_| Ok(())).unwrap();
    let call = |name: &str, args: Value| {
        let answer = host.call(Call { name: name.to_owned(), project: Some(project), args })?;
        Ok::<Value, AppError>(serde_json::from_str(&answer.into_json()?).unwrap())
    };
    let list = call("list/open", json!({ "source": "test/closed" })).unwrap()["list"].as_u64().unwrap();
    *source.0.lock().unwrap() = Some((Arc::downgrade(&host), list));
    for command in ["list/refresh", "list/refresh"] {
        assert_eq!(call(command, json!({ "list": list })).unwrap_err().code, ErrorCode::NotFound);
    }
    assert!(call("list/window", json!({ "list": list, "first": 0, "count": 1 })).is_err());
}
