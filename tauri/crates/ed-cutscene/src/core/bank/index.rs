//! What new events and cuts can be made from, out of all cutscenes.

use sb_contract::{Result, TaskContext};
use sb_scripts::mqb;

use super::loading::Reading;
use super::CutsceneBank;
use crate::core::actors::ActorTemplate;
use crate::core::resource_types::{can_template, name_key};
use crate::core::starter::{sort_sources, sources, StarterSource};
use crate::core::Content;

/// An event of one type of resources, to make others like. The parameters of a type are the same in every cutscene.
#[derive(Debug, Clone, PartialEq)]
pub struct EventTemplate {
    pub kind: i32,
    /// `s10_00_0020 cut0010`
    pub source: String,
    pub resource: mqb::Resource,
    pub event: mqb::Event,
    /// Of its timeline.
    pub parameters: Vec<mqb::Parameter>,
}

#[derive(Debug, Clone, Default)]
pub struct Index {
    /// One for each type, by their names in the user's language.
    pub templates: Vec<EventTemplate>,
    /// The simplest first.
    pub starters: Vec<StarterSource>,
}

/// What cutscenes are made of, one after the other until `found` says that it is enough. Those that are open come with their
/// unsaved edits, and the others are read for it, without their Havok files.
fn visit(cx: &TaskContext, mut found: impl FnMut(&str, &Content) -> bool) -> Result<Reading> {
    let (reading, cutscenes) = cx.read(|project| {
        let bank = project.parts.get::<CutsceneBank>()?;
        let wanted = bank
            .cutscenes()
            .map(|cutscene| (cutscene.name.clone(), cutscene.path.clone(), cutscene.content().cloned()));
        Ok((Reading::new(project)?, wanted.collect::<Vec<_>>()))
    })?;
    for (name, path, content) in cutscenes {
        cx.check()?;
        let content = match content {
            Some(content) => content,
            None => {
                let Ok(mqb) = reading.data(&path).and_then(|data| reading.mqb(&data)) else { continue };
                let mut id = 0;
                let mut new_id = || {
                    id += 1;
                    id
                };
                Content::new(mqb, &mut new_id).into()
            }
        };
        if found(&name, &content) {
            break;
        }
    }
    Ok(reading)
}

/// An actor of any other cutscene to make others like, for one that has none.
pub fn actor_template(cx: &TaskContext) -> Result<Option<ActorTemplate>> {
    let mut template = None;
    visit(cx, |_, content| {
        template = ActorTemplate::find(content, None);
        template.is_some()
    })?;
    Ok(template)
}

/// Reads all cutscenes for it, which takes a while. Those that are open count with their unsaved edits.
pub fn index(cx: &TaskContext) -> Result<Index> {
    let mut index = Index::default();
    let reading = visit(cx, |name, content| {
        index.starters.extend(sources(name, content));
        add_templates(&mut index.templates, name, content);
        false
    })?;
    sort_sources(&mut index.starters);
    let type_name = |template: &EventTemplate| match name_key(template.kind) {
        Some(key) => (reading.text)(&key, &[]),
        None => (reading.text)("CUTSCENE_Type_Unknown", &[&template.kind.to_string()]),
    };
    index.templates.sort_by_cached_key(|template| type_name(template).to_uppercase());
    Ok(index)
}

fn add_templates(templates: &mut Vec<EventTemplate>, name: &str, content: &Content) {
    for cut in &content.cuts {
        for timeline in &cut.timelines {
            for event in &timeline.events {
                let Some(resource) = content.resource_of(event) else { continue };
                let kind = resource.kind();
                if can_template(kind) && !templates.iter().any(|template| template.kind == kind) {
                    templates.push(EventTemplate {
                        kind,
                        source: format!("{name} {}", cut.name),
                        resource: resource.data.clone(),
                        event: event.data.clone(),
                        parameters: timeline.parameters.clone(),
                    });
                }
            }
        }
    }
}
