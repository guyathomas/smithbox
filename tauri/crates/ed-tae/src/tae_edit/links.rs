use sb_contract::{Project, Result, TaskContext};
use sb_core::reference_helpers::{Found, Link, Resolved, Resolver};
use sb_project::project_model::ProjectModel;

use super::navigate::find_source;
use crate::tae_data::{read_copy, Reading, TimeActBanks, TimeActSource};

/// Finds the animation that a value in another editor stands for, among the time acts of its character.
///
/// Those of a source that isn't open aren't known: it would have to be read. A search does that.
pub(crate) struct AnimationResolver;

fn found(source: &TimeActSource, id: i64) -> Found {
    let command = format!("tae/select/{}/{id}", source.name);
    Found { text: source.rules.animation_name(id), command, ..Found::default() }
}

impl Resolver for AnimationResolver {
    fn resolve(&self, project: &Project, link: &Link, id: i64) -> Option<Resolved> {
        let Link::Animation { character: Some(character), .. } = link else { return None };
        let banks = project.parts.get::<TimeActBanks>().ok()?;
        Some(match find_source(banks, character) {
            // It may still be found
            None if banks.is_scanning() => Resolved::Reading,
            None => Resolved::Found(Vec::new()),
            Some(source) if source.open().is_none() => Resolved::Unread,
            Some(source) => Resolved::Found(source.find_animation(id).map(|_| found(source, id)).into_iter().collect()),
        })
    }

    fn search(&self, cx: &TaskContext, link: &Link, id: i32) -> Option<Result<Option<String>>> {
        let Link::Animation { character: Some(character), .. } = link else { return None };
        Some(search(cx, character, id.into()))
    }
}

/// The command that shows the animation, if the character has it.
fn search(cx: &TaskContext, character: &str, id: i64) -> Result<Option<String>> {
    let answer = cx.read(|project| {
        let banks = project.parts.get::<TimeActBanks>()?;
        let Some(source) = find_source(banks, character) else { return Ok(Err(None)) };
        let command = found(source, id).command;
        if source.open().is_some() {
            return Ok(Err(source.find_animation(id).map(|_| command)));
        }
        let files = project.parts.get::<ProjectModel>()?.files.clone();
        Ok(Ok((files, Reading::of(project)?, source.path.clone(), source.rules, command)))
    })?;
    let (files, reading, path, rules, command) = match answer {
        Ok(unread) => unread,
        Err(known) => return Ok(known),
    };
    let entries = read_copy(&files, &path, rules, &reading, &|| cx.check())?;
    let has_it = entries.iter().any(|entry| {
        let animations = entry.time_act.iter().flat_map(|time_act| &time_act.animations);
        { animations }.any(|animation| entry.full_id(rules, animation) == id)
    });
    Ok(has_it.then_some(command))
}
