//! The graph, its name tables and its action scripts use the same
//! documents and histories as the Behavior Editor. AC6 uses BHV instead.
mod catalog;
mod generators;
mod links;
mod names;
mod read;
mod scripts;
mod states;
mod templates;

use super::super::{
    source::{change_at, Group},
    tools::vanilla::refused,
    Checked, EditorPart, Hints, Issue, Kind, Tool, ToolCall, ToolError, ToolResult,
};
use super::{
    bhv,
    havok::{self, File, References},
};
use ed_havok::{
    bank::{self, Category},
    behavior_core::{Behavior, Symbols},
    behavior_ops::{self as ops, BehaviorEdit},
    bhv_backend,
    doc_model::{HavokDoc, HavokMeta, IndexRole, Place},
};
use sb_contract::{Description, HistoryId, Project, Registry, TaskContext};
use sb_edit::Edit;
use sb_project::project_model::uses_bhv_behaviors;
use sb_settings::Localization;
use serde_json::{json, Value};
use std::sync::Arc;

use generators::*;
use links::*;
use names::*;
use read::*;
use scripts::*;
use states::*;
use templates::*;

pub(super) fn register(r: &mut Registry) {
    r.service::<dyn EditorPart>(Arc::new(Part));
    Group::new("behaviors", catalog::tools).when(|p| havok::view(p, bank::BEHAVIOR).is_ok()).register(r);
}

struct Part;
impl EditorPart for Part {
    fn name(&self) -> &'static str {
        "behaviors"
    }
    fn id(&self) -> &'static str {
        bank::BEHAVIOR
    }
    fn require(&self, p: &Project) -> ToolResult<()> {
        history(p).map(|_| ())
    }
    fn history(&self, p: &Project, _: &ToolCall) -> ToolResult<HistoryId> {
        history(p)
    }
    fn words(&self) -> (&'static str, &'static str) {
        ("behavior", "behavior file(s)")
    }
    fn check(&self, c: &ToolCall) -> ToolResult<Checked> {
        let (project, bhv) =
            c.read(|p| Ok((p.id, uses_bhv_behaviors(sb_core::app_host::descriptor(p)?.project_type))))?;
        if bhv {
            return bhv::check(c, project);
        }
        let (Some(binder), Some(graph)) = (c.trimmed("file"), c.trimmed("graph")) else {
            return Err(ToolError::new(
                "behaviors checks need 'file' (the binder, e.g. c0000) and 'graph' (as list_behavior_graphs gives it).",
            ));
        };
        let file = File::named(c, Category::Behavior, binder, graph)?;
        c.read_at(project, |p| {
            let g = Graph::new(p, &file)?;
            let b = g.behavior();
            let words = p.shared.get::<Localization>();
            let meta = HavokMeta::of(&p.shared);
            let issues = b
                .problems(&meta)
                .into_iter()
                .map(|problem| Issue {
                    severity: crate::mcp_host::IssueSeverity::Error,
                    file: Some(binder.to_owned()),
                    location: Some(b.label(&problem.object)),
                    kind: "Behavior".into(),
                    message: problem.text(&words),
                })
                .collect();
            Ok(Checked { files: vec![format!("{binder}/{}", file.name)], issues })
        })
    }
}

fn history(p: &Project) -> ToolResult<HistoryId> {
    if uses_bhv_behaviors(sb_core::app_host::descriptor(p)?.project_type) {
        bhv::bank(p)?;
        Ok(bhv_backend::HISTORY)
    } else {
        havok::view(p, bank::BEHAVIOR)
    }
}

struct Graph<'a> {
    doc: &'a HavokDoc,
    symbols: Arc<Symbols>,
    refs: References,
}

impl<'a> Graph<'a> {
    fn new(p: &'a Project, file: &File) -> ToolResult<Self> {
        let doc = file.get(p)?;
        let symbols = Symbols::of(doc).ok_or_else(|| {
            ToolError::new(format!("{} is not a behavior graph (it has no behavior string data).", file.name))
        })?;
        let refs = References::behavior(Behavior::new(doc.document(), &symbols));
        Ok(Self { doc, symbols, refs })
    }

    fn behavior(&self) -> Behavior<'_> {
        Behavior::new(self.doc.document(), &self.symbols)
    }

    fn node(&self, name: &str) -> ToolResult<Place> {
        Ok(self.refs.find(name)?.place.clone())
    }

    fn reference(&self, at: &Place) -> String {
        self.refs.key(at).map(str::to_owned).unwrap_or_else(|| self.behavior().label(at))
    }
}

fn read(c: &ToolCall, f: impl FnOnce(&Project, &File, &Graph) -> ToolResult<Value>) -> ToolResult<Value> {
    let file = File::open(c, Category::Behavior)?;
    c.read_at(file.project, |p| f(p, &file, &Graph::new(p, &file)?))
}

/// Gather edits on the original document, execute the grouped action
/// once, then rebuild references on the resulting graph. A new ordinal
/// can change the keys of previously named nodes.
fn edit<T>(
    c: &ToolCall,
    title: &str,
    character: bool,
    prepare: impl FnOnce(&Project, &Graph, &mut BehaviorEdit) -> ToolResult<T>,
    describe: impl FnOnce(&Graph, T) -> Value,
) -> ToolResult<Value> {
    c.require_edits()?;
    let file = File::open(c, Category::Behavior)?;
    let companion = if character {
        let cx = TaskContext::detached(c.host(), Some(file.project));
        ops::open_character_file(&cx, file.doc).map_err(refused)?
    } else {
        None
    };
    change_at(c, file.project, |p| {
        let before = Graph::new(p, &file)?;
        let mut edit = BehaviorEdit::new(p, file.doc, companion).map_err(refused)?;
        let answer = prepare(p, &before, &mut edit)?;
        let action = edit
            .finish(Description::new(title))
            .map_err(refused)?
            .ok_or_else(|| ToolError::new("The edit could not be made."))?;
        p.execute(history(p)?, Box::new(action)).map_err(refused)?;
        let result = describe(&Graph::new(p, &file)?, answer);
        Ok(json!({"binder":file.binder,"file":file.name,"result":result}))
    })
}
