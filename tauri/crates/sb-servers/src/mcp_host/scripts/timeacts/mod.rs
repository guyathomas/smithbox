//! Time act sources, animation events and reversible editor actions.
mod catalog;
mod edit;
mod read;
mod reference;
mod report;

use super::super::{
    source::{change_at, components, current, status, vector, Group},
    tools::vanilla::refused,
    Checked, EditorPart, Hints, Issue, Kind, Resource, Tool, ToolCall, ToolError, ToolResult,
};
use ed_tae::{
    tae_data::{self, Animation, SourceKind, TimeActAssets, TimeActBanks, TimeActDef, TimeActEntry, TimeActSource},
    tae_edit::{self, actions, TimeActViews},
};
use edit::{add_time_act_event, delete_time_act_events, set_time_act_event};
use read::{get_time_act_animation, list_time_act_animations, list_time_act_sources, select_time_act_animation};
use reference::time_act_events;
use sb_contract::{HistoryId, Project, ProjectId, Registry, TaskContext};
use sb_edit::Edit;
use sb_scripts::tae::{self, ParamValue};
use sb_settings::{Localization, Settings};
use serde_json::{json, Value};
use std::sync::Arc;

pub(super) fn register(r: &mut Registry) {
    r.service::<dyn EditorPart>(Arc::new(Part));
    Group::new("timeacts", catalog::tools).reference(catalog::resources).register(r);
}

struct Part;
impl EditorPart for Part {
    fn name(&self) -> &'static str {
        "timeacts"
    }
    fn id(&self) -> &'static str {
        "tae"
    }
    fn require(&self, p: &Project) -> ToolResult<()> {
        bank(p).map(|_| ())
    }
    fn history(&self, p: &Project, _: &ToolCall) -> ToolResult<HistoryId> {
        Ok(tae_edit::history(view(p)?))
    }
    fn words(&self) -> (&'static str, &'static str) {
        ("time act", "time act source(s)")
    }
    fn check(&self, c: &ToolCall) -> ToolResult<Checked> {
        report::check(c)
    }
    fn compare(&self, c: &ToolCall) -> ToolResult<Value> {
        report::compare(c)
    }
    fn revert(&self, c: &ToolCall) -> ToolResult<Value> {
        report::revert(c)
    }
}

fn view(p: &Project) -> ToolResult<u32> {
    let views = p.parts.get::<TimeActViews>()?;
    let view = views.active();
    views.get(view).map_err(|_| ToolError::new("The Time Act Editor has no open view."))?;
    Ok(view)
}
fn bank(p: &Project) -> ToolResult<&TimeActBanks> {
    let bank = p
        .parts
        .get::<TimeActBanks>()
        .map_err(|_| ToolError::new("The Time Act Editor is not enabled for this project."))?;
    view(p)?;
    Ok(bank)
}

struct Source {
    project: ProjectId,
    uid: u32,
}
impl Source {
    fn open(c: &ToolCall, field: &str) -> ToolResult<Self> {
        let name = c.trimmed(field).ok_or_else(|| {
            ToolError::new("A source name is required (e.g. c2010). Use list_time_act_sources to see them.")
        })?;
        let src = c.read(|p| {
            let bank = bank(p)?;
            let found = bank.all_sources().find(|src| src.name.eq_ignore_ascii_case(name)).ok_or_else(|| {
                if bank.is_scanning() {
                    ToolError::new(format!(
                        "Source '{name}' not found yet: the source list is still being built. Try again in a moment."
                    ))
                } else {
                    ToolError::new(format!("Source '{name}' not found. Use list_time_act_sources to see the names."))
                }
            })?;
            Ok(Self { project: p.id, uid: found.uid })
        })?;
        let cx = TaskContext::detached(c.host(), Some(src.project));
        tae_data::open_source(&cx, src.uid)
            .map_err(|e| ToolError::new(format!("{name} could not be read: {}", e.message)))?;
        Ok(src)
    }
    fn get<'a>(&self, p: &'a Project) -> ToolResult<&'a TimeActSource> {
        current(p, self.project)?;
        let source = bank(p)?.source(self.uid)?;
        if source.entries().is_empty() {
            return Err(ToolError::new(format!("{} holds no time acts.", source.name)));
        }
        Ok(source)
    }
}

fn animation<'a>(source: &'a TimeActSource, given: &str) -> ToolResult<(&'a TimeActEntry, &'a Arc<Animation>)> {
    let wanted = given.trim();
    if wanted.is_empty() {
        return Err(ToolError::new(
            "An animation name is required (e.g. a000_003000). Use list_time_act_animations to see them.",
        ));
    }
    if let Some(found) = wanted.parse().ok().and_then(|id| source.find_animation(id)) {
        return Ok(found);
    }
    source
        .entries()
        .iter()
        .find_map(|entry| {
            let anim = entry
                .time_act
                .as_ref()?
                .animations
                .iter()
                .find(|a| source.animation_name(entry, a).eq_ignore_ascii_case(wanted))?;
            Some((entry, anim))
        })
        .ok_or_else(|| {
            ToolError::new(format!(
                "{} has no animation '{wanted}'. Use list_time_act_animations to see them.",
                source.name
            ))
        })
}

fn number(value: f32) -> Value {
    serde_json::from_str(&sb_params::format_f32(value)).unwrap_or(Value::Null)
}

fn text(value: &ParamValue) -> String {
    match value {
        ParamValue::B(b) => b.to_string(),
        ParamValue::Aob(bytes) => bytes.iter().map(|b| format!("{b:02X}")).collect(),
        ParamValue::F32Grad(v) => vector(&[v.x, v.y]),
        _ => value.to_string(),
    }
}

fn change(
    c: &ToolCall,
    field: &str,
    apply: impl FnOnce(&mut Project, &Source, u32) -> ToolResult<Value>,
) -> ToolResult<Value> {
    c.require_edits()?;
    let src = Source::open(c, field)?;
    change_at(c, src.project, |p| apply(p, &src, view(p)?))
}
