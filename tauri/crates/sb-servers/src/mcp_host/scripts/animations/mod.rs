//! Read the files independently of the editor's open character and its work
//! files. Unsaved or unexported edits are reported, never sampled in place
//! of the published clip.
mod catalog;
mod sample;
use super::super::{
    source::{vector, Group},
    Kind, Tool, ToolCall, ToolError, ToolResult,
};
use ed_animation::bank::{self, AnimationBank, Inspection};
use sample::{get_animation, position};
use sb_contract::{Project, Registry, TaskContext};
use sb_edit::Edit;
use sb_project::project_model::ProjectModel;
use sb_resources::animation_data::is_supported_game;
use serde_json::{json, Value};
use std::collections::HashSet;

pub(super) fn register(r: &mut Registry) {
    Group::new("animations", catalog::tools).when(|p| bank(p).is_ok()).register(r);
}

fn bank(p: &Project) -> ToolResult<&AnimationBank> {
    let bank = p
        .parts
        .get::<AnimationBank>()
        .map_err(|_| ToolError::new("The Animation Editor is not enabled for this project."))?;
    let game = p.parts.get::<ProjectModel>()?.descriptor.project_type;
    if !is_supported_game(game) {
        return Err(ToolError::new(format!("The Animation Editor doesn't support {game}.")));
    }
    Ok(bank)
}

fn matches(c: &ToolCall) -> impl Fn(&str) -> bool {
    let query = c.trimmed("filter").unwrap_or_default().to_lowercase();
    move |name| query.is_empty() || name.to_lowercase().contains(&query)
}

fn list_animation_characters(c: &ToolCall) -> ToolResult<Value> {
    let matches = matches(c);
    c.read(|p| {
        let open = bank(p)?.open().ok();
        let mut names = bank::characters(&p.parts.get::<ProjectModel>()?.locator);
        names.retain(|n| matches(n));
        let total = names.len();
        names.truncate(500);
        Ok(json!({"total":total,"characters":names,"open":open.map(|o|&o.character.name),
       "openHasUnsavedChanges":open.filter(|o|p.documents().is_unsaved(o.doc)).map(|_|true)}))
    })
}

struct Files {
    data: Inspection,
    edited: HashSet<String>,
}

impl Files {
    fn read(c: &ToolCall) -> ToolResult<Self> {
        let name = c
            .trimmed("character")
            .ok_or_else(|| ToolError::new("A character is required (e.g. c3000). Use list_animation_characters."))?;
        let (project, name) = c.read(|p| {
            bank(p)?;
            let name = bank::characters(&p.parts.get::<ProjectModel>()?.locator)
                .into_iter()
                .find(|n| n.eq_ignore_ascii_case(name))
                .ok_or_else(|| {
                    ToolError::new(format!("No animated character '{name}'. Use list_animation_characters."))
                })?;
            Ok((p.id, name))
        })?;
        let cx = TaskContext::detached(c.host(), Some(project));
        let data = bank::inspect(&cx, &name)
            .map_err(|_| ToolError::new(format!("{name}'s animations could not be read. Check the Smithbox log.")))?;
        let edited = c.read_at(project, |p| {
            let Some(open) = bank(p)?.open().ok().filter(|o| o.character.name.eq_ignore_ascii_case(&name)) else {
                return Ok(HashSet::new());
            };
            Ok(open
                .clips()
                .iter()
                .filter(|s| open.state(s.id).is_edited)
                .chain(open.deleted())
                .map(|s| s.name.to_ascii_lowercase())
                .collect())
        })?;
        Ok(Self { data, edited })
    }

    fn used(&self, id: i64) -> Option<bool> {
        self.data.character.behavior_clips.as_ref().map(|set| set.contains(&id) || self.data.time_acts.uses(id))
    }

    fn edited(&self, name: &str) -> bool {
        self.edited.contains(&name.to_ascii_lowercase())
    }
}

fn list_animations(c: &ToolCall) -> ToolResult<Value> {
    let files = Files::read(c)?;
    let character = &files.data.character;
    let matches = matches(c);
    let offset = c.integer("offset");
    let clips: Vec<_> = files.data.clips.iter().filter(|s| matches(&s.name)).collect();
    let items: Vec<_> = clips
        .iter()
        .skip(offset.max(0) as usize)
        .take(c.limit("limit", 1000))
        .map(|s| {
            json!({"name":s.name,"id":s.animation_id,"binder":s.binder.file_name(),
             "behavior":files.used(s.animation_id).filter(|b|*b),
             "events":files.data.time_acts.events(s.animation_id).filter(|e|!e.is_empty()).map(|e|e.len()),
             "edited":files.edited(&s.name).then_some(true)})
        })
        .collect();
    Ok(
        json!({"character":character.name,"set":(!character.set.eq_ignore_ascii_case(&character.name)).then_some(&character.set),
      "total":clips.len(),"offset":offset,"animations":items}),
    )
}

fn get_animation_skeleton(c: &ToolCall) -> ToolResult<Value> {
    let files = Files::read(c)?;
    let character = &files.data.character;
    let skeleton = character.skeleton();
    let matches = matches(c);
    let bones: Vec<_> = skeleton.bones.iter().enumerate().filter(|(_, b)| matches(&b.name)).collect();
    let items: Vec<_> = bones
        .iter()
        .take(500)
        .map(|(i, b)| {
            json!({"index":i,"name":b.name,
        "parent":b.parent.and_then(|j|skeleton.bones.get(j)).map(|p|&p.name),
        "translation":position(b.reference_pose.translation)})
        })
        .collect();
    let slots =
        (!skeleton.float_slots.is_empty()).then(|| skeleton.float_slots.iter().map(|s| &s.name).collect::<Vec<_>>());
    Ok(
        json!({"character":character.name,"skeleton":skeleton.name,"total":bones.len(),"bones":items,"floatSlots":slots}),
    )
}
