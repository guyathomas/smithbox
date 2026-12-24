//! New entries after the active one (`TextEntryCreatorTool.cs`).

use std::collections::HashSet;

use sb_contract::{DocId, Project, Registry, Result};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::selection::{project_is_idle, too_many, MOST_AT_ONCE};
use super::views::TextViews;
use super::{execute, words, OfView};
use crate::text_core::{group_of, AddEntries, FmgDoc, NewEntry, TextAssets, TextBanks};

pub(super) fn register(r: &mut Registry) {
    r.query("text/creator", |project, args: OfView| start(project, args.view));
    r.query("text/creator/templates", templates);
    r.edit("text/creator/create", create);
}

/// What the tool starts with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TextCreator {
    pub entry: u32,
    pub id: i32,
    /// The entry has no text, so that nothing can be made after it.
    pub is_null: bool,
    /// Those of its group, or only its own without a label.
    pub slots: Vec<CreatorSlot>,
    pub docs: Vec<DocId>,
    pub version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CreatorSlot {
    pub label: Option<String>,
    /// Empty when the group doesn't have the entry.
    pub text: String,
    /// The template goes to this one.
    pub has_template: bool,
}

struct Slot<'a> {
    fmg: &'a FmgDoc,
    creator: CreatorSlot,
}

/// Also when the entries of a group aren't edited together, as in C#.
fn slots(project: &Project, entry: u32) -> Result<Vec<Slot<'_>>> {
    let (banks, assets) = (project.parts.get::<TextBanks>()?, project.parts.get::<TextAssets>()?);
    let Some((fmg, index)) = banks.find(entry) else { return Ok(Vec::new()) };
    let words = words(project);
    let text = |fmg: &FmgDoc, index: usize| fmg.entries()[index].text.clone().unwrap_or_default();
    let Some(group) = group_of(banks, assets, entry) else {
        let creator = CreatorSlot { label: None, text: text(fmg, index), has_template: true };
        return Ok(vec![Slot { fmg, creator }]);
    };
    let title = group.iter().position(|member| member.slot.is_title()).unwrap_or(0);
    let slot = |(at, member): (usize, &crate::text_core::GroupMember<'_>)| CreatorSlot {
        label: Some(member.slot.label(&words)),
        text: member.index.map(|index| text(member.fmg, index)).unwrap_or_default(),
        has_template: at == title,
    };
    let creators: Vec<_> = group.iter().enumerate().map(slot).collect();
    Ok(group.iter().zip(creators).map(|(member, creator)| Slot { fmg: member.fmg, creator }).collect())
}

fn active(project: &Project, view: u32) -> Result<Option<u32>> {
    project.parts.get::<TextViews>()?.get(view)?.active(project)
}

/// Null without an active entry.
fn start(project: &Project, view: u32) -> Result<Option<TextCreator>> {
    let Some(entry) = active(project, view)? else { return Ok(None) };
    let Some((fmg, index)) = project.parts.get::<TextBanks>()?.find(entry) else { return Ok(None) };
    let slots = slots(project, entry)?;
    let own = &fmg.entries()[index];
    Ok(Some(TextCreator {
        entry,
        id: own.id,
        is_null: own.text.is_none(),
        docs: slots.iter().map(|slot| slot.fmg.id).collect(),
        slots: slots.into_iter().map(|slot| slot.creator).collect(),
        version: project.version(),
    }))
}

/// Names for a series of entries, such as those of the infusions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TextTemplate {
    pub name: String,
    pub is_prefix: bool,
    pub amount: i32,
    pub spacing: i32,
    pub entries: Vec<String>,
}

fn templates(project: &Project, (): ()) -> Result<Vec<TextTemplate>> {
    let words = words(project);
    let templates = project.parts.get::<TextAssets>()?.templates.iter();
    let template = |template: &crate::text_core::IncrementalTemplate| TextTemplate {
        name: match template.localization_key.as_deref().filter(|key| words.has(key)) {
            Some(key) => words.get(key).to_owned(),
            None => template.name.clone().unwrap_or_default(),
        },
        is_prefix: template.apply_as_prefix,
        amount: template.amount,
        spacing: template.increment_id,
        entries: template.entries.iter().map(|entry| entry.clone().unwrap_or_default()).collect(),
    };
    Ok(templates.map(template).collect())
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "CreateTexts")]
pub struct Create {
    pub view: u32,
    /// The ID of the first entry, normally that of the active one, which is left out then.
    pub first: i32,
    /// How many come behind the first one.
    pub amount: u32,
    /// From one ID to the next.
    pub spacing: i32,
    /// For each slot. Null makes no entry there.
    pub texts: Vec<Option<String>>,
    /// What each one gets, the first one included. Those behind the last one of it get nothing.
    pub template: Vec<String>,
    /// In front of the text instead of behind it.
    pub is_prefix: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "CreatedTexts")]
pub struct Created {
    pub count: usize,
    /// IDs that are taken in one of the files, or can't be one. Without that of the active entry.
    pub taken: Vec<String>,
}

/// How many of the IDs that are taken the message names.
const MOST_NAMED: usize = 20;

/// An ID that the file of the active entry has makes no entry at all.
fn create(project: &mut Project, args: Create) -> Result<Created> {
    let nothing = Created { count: 0, taken: Vec::new() };
    if args.amount > MOST_AT_ONCE {
        return Err(too_many(project));
    }
    project_is_idle(project)?;
    let Some(entry) = active(project, args.view)? else { return Ok(nothing) };
    let Some((own, index)) = project.parts.get::<TextBanks>()?.find(entry) else { return Ok(nothing) };
    if own.entries()[index].text.is_none() {
        return Ok(nothing);
    }
    let own_id = i64::from(own.entries()[index].id);
    let slots = slots(project, entry)?;
    let mut claimed: HashSet<(DocId, i32)> = HashSet::new();
    let (mut new, mut taken) = (Vec::new(), Vec::new());
    for step in 0..=args.amount {
        let id = i64::from(args.first) + i64::from(args.spacing) * i64::from(step);
        let mut is_free = |fmg: &FmgDoc, id: i32| !fmg.has_id(id) && claimed.insert((fmg.id, id));
        let Some(valid) = i32::try_from(id).ok().filter(|id| *id >= 0 && !own.has_id(*id)) else {
            if id != own_id {
                taken.push(id);
            }
            continue;
        };
        let template = args.template.get(step as usize).map(String::as_str).unwrap_or_default();
        let mut is_taken = false;
        for (slot, text) in slots.iter().zip(&args.texts) {
            let Some(text) = text else { continue };
            if !is_free(slot.fmg, valid) {
                is_taken = true;
                continue;
            }
            let text = match (slot.creator.has_template, args.is_prefix) {
                (true, true) => format!("{template}{text}"),
                (true, false) => format!("{text}{template}"),
                (false, _) => text.clone(),
            };
            new.push(NewEntry { fmg: slot.fmg.id, id: valid, text: Some(text) });
        }
        if is_taken {
            taken.push(id);
        }
    }
    taken.dedup();
    let taken: Vec<_> = taken.iter().map(i64::to_string).collect();
    let count = new.len();
    let action = AddEntries::new(project, new)?.map(|action| action.shown_in(args.view));
    execute(project, args.view, action)?;
    if !taken.is_empty() {
        let ids: Vec<_> = taken.iter().take(MOST_NAMED).map(String::as_str).collect();
        let more = if taken.len() > MOST_NAMED { ", ..." } else { "" };
        let ids = format!("{}{more}", ids.join(", "));
        tracing::warn!("{}", words(project).format("TEXT_Creator_Entries_ID_Collision", &[&ids]));
    }
    Ok(Created { count, taken })
}
