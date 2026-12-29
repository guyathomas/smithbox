//! What the panels show beside their lists.

use sb_contract::{DocId, Project, ProjectType, Registry, Result};
use sb_project::project_model::{uses_bhv_behaviors, ProjectModel};
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::animations::{full_name, Clipboard};
use super::words;
use crate::tae_data::{registration, text_of, why_not_register, SourceKind, TimeActBanks};
use crate::tae_edit::TimeActViews;

pub(super) fn register(r: &mut Registry) {
    r.query("tae/view/panels", panels);
    r.query("tae/time-act/check-name", check_name);
    r.query("tae/animation/check-id", check_id);
    r.query("tae/registration", register_in_behavior);
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "PanelsOfView")]
pub struct OfPanels {
    pub view: u32,
}

/// What a view shows, for the panels with the lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TimeActPanels {
    /// How many of the files that may have time acts were looked into.
    pub scanned: usize,
    pub to_scan: usize,
    /// Behavior files have time acts in this game.
    pub has_behaviors: bool,
    /// What other games call objects are assets in this one.
    pub has_assets: bool,
    /// The setting `TimeActEditor_Save_Krak_As_Deflate` is for this game.
    pub can_save_deflate: bool,
    pub source: Option<u32>,
    pub source_name: Option<String>,
    pub kind: Option<SourceKind>,
    /// Call `tae/view/read`: the source isn't read yet, or a link waits to be followed.
    pub is_waiting: bool,
    pub time_act: Option<u32>,
    pub time_act_name: Option<String>,
    /// The time act could be read.
    pub is_readable: bool,
    /// The names that time acts of the source have: `aXXX`.
    pub name_mask: String,
    /// Why the game doesn't use the time act.
    pub warning: Option<String>,
    pub animation: Option<u32>,
    pub animation_name: Option<String>,
    /// Why the source can't be in the Behavior Editor.
    pub why_not_register: Option<String>,
    /// The name of the animation that was copied.
    pub copied: Option<String>,
    pub docs: Vec<DocId>,
    pub version: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub focus_request: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub read_request: Option<u32>,
}

fn panels(project: &Project, args: OfPanels) -> Result<TimeActPanels> {
    let views = project.parts.get::<TimeActViews>()?;
    let view = views.get(args.view)?;
    let banks = project.parts.get::<TimeActBanks>()?;
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let source = view.source().and_then(|source| banks.source(source).ok());
    let entry = source.and_then(|source| source.entry(view.entry()?));
    let animation = view.animation().and_then(|animation| banks.find_animation(animation).ok());
    let warning = source.zip(entry).filter(|(source, entry)| !source.rules.is_loaded(entry.file.category));
    let warning = warning.map(|(source, entry)| {
        let last = source.rules.last_loaded_name().unwrap_or_default();
        words(project, "TAE_SelectionWindow_Not_Loaded", &[&entry.file.name, &last])
    });
    let why_not_register = match source {
        Some(source) => why_not_register(project, source, &text_of(project.shared.get::<Localization>()))?,
        None => None,
    };
    let mask = source.map(|source| {
        let digits = source.rules.time_act_name(0).len() - 1;
        format!("a{}", "X".repeat(digits))
    });
    let open = source.and_then(|source| source.open());
    Ok(TimeActPanels {
        focus_request: views.focus_request(args.view),
        read_request: views.read_request(args.view),
        scanned: banks.scan.done,
        to_scan: banks.scan.total,
        has_behaviors: uses_bhv_behaviors(game),
        has_assets: matches!(
            game,
            ProjectType::ER | ProjectType::AC6 | ProjectType::NR | ProjectType::DB_NT | ProjectType::DB
        ),
        can_save_deflate: game == ProjectType::ER,
        source: view.source(),
        source_name: source.map(|source| source.name.clone()),
        kind: source.map(|source| source.rules.kind),
        is_waiting: views.is_waiting(args.view, banks),
        time_act: view.entry(),
        time_act_name: entry.map(|entry| entry.file.name.clone()),
        is_readable: entry.is_some_and(|entry| entry.time_act.is_some()),
        name_mask: mask.unwrap_or_default(),
        warning,
        animation: view.animation(),
        animation_name: animation.map(|(source, entry, animation)| source.animation_name(entry, animation)),
        why_not_register,
        copied: Clipboard::get(project).map(|copied| copied.name.clone()),
        docs: open.map(|open| open.doc).into_iter().collect(),
        version: project.version(),
    })
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CheckTimeActName {
    pub time_act: u32,
    pub name: String,
}

/// Why a time act can't get this name. Null when it can.
fn check_name(project: &Project, args: CheckTimeActName) -> Result<Option<String>> {
    let (source, entry) = project.parts.get::<TimeActBanks>()?.find_entry(args.time_act)?;
    let text = text_of(project.shared.get::<Localization>());
    Ok(source.check_name(args.name.trim(), Some(entry.uid), &text).err())
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct CheckAnimationId {
    pub animation: u32,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CheckedAnimationId {
    /// The ID that it has.
    pub current: String,
    /// Why it can't be used.
    pub refusal: Option<String>,
    /// The name of the animation with this ID.
    pub name: Option<String>,
    /// It is the one that it has.
    pub is_same: bool,
}

/// The rules of the field in the properties: a whole number that no other animation of the time act has.
fn check_id(project: &Project, args: CheckAnimationId) -> Result<CheckedAnimationId> {
    let (source, entry, animation) = project.parts.get::<TimeActBanks>()?.find_animation(args.animation)?;
    let current = animation.data.id.to_string();
    let refused = |refusal| {
        Ok(CheckedAnimationId { current: current.clone(), refusal: Some(refusal), name: None, is_same: false })
    };
    let Ok(id) = args.text.trim().parse::<i64>() else {
        let field = words(project, "TAE_PropertiesWindow_Animation_ID", &[]);
        return refused(words(project, "TAE_PropertiesWindow_TimeAct_Invalid_Value", &[&args.text, &field]));
    };
    let mut others = entry.time_act.iter().flat_map(|time_act| &time_act.animations);
    if others.any(|other| other.uid != animation.uid && other.data.id == id) {
        return refused(words(project, "TAE_PropertiesWindow_Animation_ID_In_Use", &[&id]));
    }
    let (name, is_same) = (full_name(source, entry, id), animation.data.id == id);
    Ok(CheckedAnimationId { current, refusal: None, name: Some(name), is_same })
}

/// An animation, or all of a time act.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RegisterInBehavior {
    pub time_act: u32,
    pub animation: Option<u32>,
}

/// The link that opens the dialog of the Behavior Editor for it. Null without animations.
fn register_in_behavior(project: &Project, args: RegisterInBehavior) -> Result<Option<String>> {
    let (source, entry) = project.parts.get::<TimeActBanks>()?.find_entry(args.time_act)?;
    let animations = entry.time_act.iter().flat_map(|time_act| &time_act.animations);
    let wanted = animations.filter(|animation| args.animation.is_none_or(|only| animation.uid == only));
    Ok(registration(source, entry, wanted.map(|animation| &**animation)))
}
