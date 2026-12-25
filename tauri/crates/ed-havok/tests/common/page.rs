//! The Behavior Editor with a behavior.

use sb_contract::*;
use sb_edit::Edit;
use serde_json::{json, Value};

use super::{elden_ring, Files, World};

/// A view with the graph that the enemies share, as the project has it.
pub struct Page(pub World);

pub const OUTLINE: &str = "behavior/outline";

impl Page {
    pub fn new() -> Self {
        Self::with(&elden_ring())
    }

    pub fn with(files: &Files) -> Self {
        let world = World::of(ProjectType::ER, files);
        world.navigate("behavior", &["select", "c2010", "c9997.hkx"]).unwrap();
        world.follow("behavior").unwrap();
        world.task::<()>("behavior/changes/load", json!({ "view": 0 })).unwrap();
        Self(world)
    }

    pub fn info(&self) -> Value {
        self.0.call("behavior/view/info", json!({ "view": 0 })).unwrap()
    }

    pub fn selected(&self) -> Value {
        self.0.call("behavior/view/selected", json!({ "view": 0 })).unwrap()
    }

    pub fn contents(&self, contents: &str) {
        self.0.call::<()>("behavior/contents", json!({ "view": 0, "contents": contents })).unwrap();
    }

    pub fn outline(&self) -> Vec<Value> {
        self.0.rows(OUTLINE, json!({ "view": 0 }))
    }

    /// The labels of the rows, each with its depth.
    pub fn tree(&self) -> Vec<String> {
        let line = |row: &Value| format!("{} {}", row["depth"], row["cells"][0].as_str().unwrap());
        self.outline().iter().map(line).collect()
    }

    pub fn list(&self, contents: &str, more: Value) -> Vec<Value> {
        let source = if matches!(contents, "Events" | "Variables") { "behavior/names" } else { "behavior/objects" };
        self.0.rows(source, args(contents, more))
    }

    pub fn cells(&self, contents: &str, more: Value, cell: usize) -> Vec<String> {
        let rows = self.list(contents, more);
        rows.iter().map(|row| row["cells"][cell].as_str().unwrap().to_owned()).collect()
    }

    /// Selects a row of a list by its first cell, as a click does.
    pub fn pick(&self, contents: &str, name: &str, mode: &str) {
        self.contents(contents);
        let source = if matches!(contents, "Events" | "Variables") { "behavior/names" } else { "behavior/objects" };
        self.0.select(source, args(contents, json!({})), name, mode);
    }

    pub fn uses(&self) -> Vec<Value> {
        self.0.rows("behavior/uses", json!({ "view": 0 })).iter().map(|row| row["cells"].clone()).collect()
    }

    pub fn show_use(&self, name: &str) {
        self.0.select("behavior/uses", json!({ "view": 0 }), name, "Replace");
    }

    pub fn navigate(&self, object: &Value) {
        self.0.call::<()>("behavior/navigate", json!({ "view": 0, "object": object })).unwrap();
    }

    pub fn go(&self, is_forward: bool) {
        self.0.call::<()>("behavior/history", json!({ "view": 0, "isForward": is_forward })).unwrap();
    }

    pub fn target(&self) -> Value {
        let info: Value = self.0.call("havok/properties/info", json!({ "editor": "behavior", "view": 0 })).unwrap();
        info["target"].clone()
    }

    pub fn properties(&self, open: &[&str]) -> Vec<Value> {
        let rows: Value = self.0.call("props/rows", json!({ "target": self.target(), "open": open })).unwrap();
        rows["rows"].as_array().unwrap().clone()
    }

    pub fn edit(&self, edit: Value) {
        let history = json!({ "editor": "behavior", "view": 0 });
        let args = json!({ "target": self.target(), "history": history, "edit": edit });
        self.0.call::<Value>("props/edit", args).unwrap();
    }

    pub fn undo(&self) {
        let history = HistoryId { editor: "behavior", view: 0 };
        self.0.host.edit_project(self.0.id, |project| project.undo(history).map(drop)).unwrap();
    }
}

pub fn args(contents: &str, more: Value) -> Value {
    let mut args = json!({ "view": 0, "contents": contents });
    args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    args
}
