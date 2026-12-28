//! New, duplicated, copied and pasted animations (`TimeActAnimationSelectionWindow.cs`).

use sb_contract::{AppError, Changes, Part, Project, Registry, Result};
use sb_edit::Edit;
use sb_scripts::tae::{self, AnimMiniHeader};
use serde::Deserialize;
use ts_rs::TS;

use super::{info, words};
use crate::tae_data::{replace_ignoring_case, Animation, CopiedAnimation, TimeActBanks, TimeActEntry, TimeActSource};
use crate::tae_edit::actions::{AddAnimations, AnimationPlace};
use crate::tae_edit::{history, TimeActViews};

pub(super) fn register(r: &mut Registry) {
    r.edit("tae/animation/create", create);
    r.edit("tae/animation/duplicate", duplicate);
    r.edit("tae/animation/copy", copy);
    r.edit("tae/animation/paste", paste);
}

/// The animation that was copied last. It can go into any time act of the project.
#[derive(Debug)]
pub struct Clipboard(CopiedAnimation);
impl Part for Clipboard {}

impl Clipboard {
    pub fn get(project: &Project) -> Option<&CopiedAnimation> {
        project.parts.get::<Self>().ok().map(|clipboard| &clipboard.0)
    }
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CreateAnimation {
    pub view: u32,
    pub time_act: u32,
    /// It gets the first free ID after that of this one, or after all without one.
    pub after: Option<u32>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OneAnimation")]
pub struct OfAnimation {
    pub view: u32,
    pub animation: u32,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PasteAnimation {
    pub view: u32,
    pub time_act: u32,
}

/// What an animation of a time act with this ID is called.
pub(super) fn full_name(source: &TimeActSource, entry: &TimeActEntry, id: i64) -> String {
    source.rules.animation_name(source.rules.full_id(entry.file.category, id))
}

/// The file name of an animation often has its own name in it, which becomes that of the new ID. Without it the fallback is
/// used.
pub(crate) fn file_name(
    source: &TimeActSource,
    entry: &TimeActEntry,
    of: &Animation,
    id: i64,
    fallback: &str,
) -> String {
    let old = source.animation_name(entry, of);
    let name = &of.data.anim_file_name;
    if name.is_empty() || !name.to_ascii_lowercase().contains(&old.to_ascii_lowercase()) {
        return fallback.to_owned();
    }
    replace_ignoring_case(name, &old, &full_name(source, entry, id))
}

fn unread() -> AppError {
    AppError::refused("The time act couldn't be read")
}

/// Adds an animation in the order of the IDs and says so in the log. Gives its name.
fn add(project: &mut Project, view: u32, entry: u32, new: tae::Animation) -> Result<(String, Changes)> {
    project.take_back()?;
    project.parts.get::<TimeActViews>()?.get(view)?;
    let action = AddAnimations::new(project, view, entry, new, AnimationPlace::ById)?;
    let added = action.animations()[0];
    let changes = project.execute(history(view), Box::new(action))?;
    let (source, entry, animation) = project.parts.get::<TimeActBanks>()?.find_animation(added)?;
    Ok((source.animation_name(entry, animation), changes))
}

fn create(project: &mut Project, args: CreateAnimation) -> Result<Changes> {
    let banks = project.parts.get::<TimeActBanks>()?;
    let (source, entry) = banks.find_entry(args.time_act)?;
    let time_act = entry.time_act.as_ref().ok_or_else(unread)?;
    let after = args.after.and_then(|after| time_act.animation(after));
    let last = time_act.animations.iter().map(|animation| animation.data.id).max();
    let start = match after.map(|after| after.data.id).or(last) {
        Some(id) => id + 1,
        None => i64::from(entry.file.category) * source.rules.category_size(),
    };
    let id = time_act.free_animation_id(start);
    let file_name = after.map(|after| file_name(source, entry, after, id, "")).unwrap_or_default();
    let header = AnimMiniHeader::Standard(tae::StandardMiniHeader::default());
    let new = tae::Animation::new(id, header, file_name);
    let (name, changes) = add(project, args.view, args.time_act, new)?;
    info(project, "TAE_AnimationWindow_Created", &[&name]);
    Ok(changes)
}

fn duplicate(project: &mut Project, args: OfAnimation) -> Result<Changes> {
    let (source, entry, animation) = project.parts.get::<TimeActBanks>()?.find_animation(args.animation)?;
    let time_act = entry.time_act.as_ref().ok_or_else(unread)?;
    let id = time_act.free_animation_id(animation.data.id + 1);
    let copy = animation.copy_as(id, file_name(source, entry, animation, id, &animation.data.anim_file_name));
    let (old, entry) = (source.animation_name(entry, animation), entry.uid);
    let (name, changes) = add(project, args.view, entry, copy)?;
    info(project, "TAE_AnimationWindow_Duplicated", &[&old, &name]);
    Ok(changes)
}

fn copy(project: &mut Project, args: OfAnimation) -> Result<()> {
    let (source, entry, animation) = project.parts.get::<TimeActBanks>()?.find_animation(args.animation)?;
    let copied = CopiedAnimation::new(source, entry, animation);
    info(project, "TAE_AnimationWindow_Copied", &[&copied.name]);
    project.parts.insert(Clipboard(copied));
    TimeActViews::tell_all(project)
}

/// Under its own ID, or the first free one after it. Its file isn't copied: it plays what its ID or its import means here.
fn paste(project: &mut Project, args: PasteAnimation) -> Result<Option<Changes>> {
    let Some(copied) = Clipboard::get(project).cloned() else { return Ok(None) };
    let (source, entry) = project.parts.get::<TimeActBanks>()?.find_entry(args.time_act)?;
    let time_act = entry.time_act.as_ref().ok_or_else(unread)?;
    if copied.big_endian != entry.big_endian() {
        let message = words(project, "TAE_AnimationWindow_Paste_Byte_Order", &[&copied.name, &entry.file.name]);
        return Err(AppError::refused(message));
    }
    let id = time_act.free_animation_id(copied.animation.id);
    let mut new = copied.animation.clone();
    new.id = id;
    new.anim_file_name = copied.file_name(&full_name(source, entry, id));
    // An animation that plays another's motion needs that one here too
    let missing = copied.imported_id().filter(|import| source.find_animation(*import).is_none());
    let missing = missing.map(|import| (source.rules.animation_name(import), source.name.clone()));
    let (name, changes) = add(project, args.view, args.time_act, new)?;
    info(project, "TAE_AnimationWindow_Pasted", &[&copied.name, &copied.source_name, &name]);
    if let Some((import, source)) = missing {
        tracing::error!("{}", words(project, "TAE_AnimationWindow_Paste_Import_Missing", &[&name, &import, &source]));
    }
    Ok(Some(changes))
}
