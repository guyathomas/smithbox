//! The lists of models and of clips (`AnimationCharacterListView.cs`, `AnimationClipListView.cs`).

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use ed_project::metadata_ui::alias_doc;
use sb_contract::event::ViewChange;
use sb_contract::list::{ListContent, ListSelection, SelectMode};
use sb_contract::{AppError, ListRow, ListSource, Project, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use sb_project::project_model::{AliasType, FileKind, ProjectModel};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::{batch, AnimationPage};
use crate::bank::{
    characters, emit, navigate, opened, select_clip, AnimatedKind, AnimationBank, ClipSource, OpenCharacter,
};

pub(super) fn register(r: &mut Registry) {
    r.list("animation/models", Arc::new(ModelList));
    r.list("animation/clip-list", Arc::new(ClipList));
    r.query("animation/model-row", model_row);
    r.query("animation/clips/state", clips_state);
    // The user doesn't want to lose the work on the open character, or it couldn't be opened
    r.edit("animation/wanted/dismiss", |project, args: DismissWanted| {
        // Another one may have been chosen meanwhile
        project.parts.get_mut::<AnimationBank>()?.wanted.take_if(|wanted| wanted.name == args.name);
        emit(project, ViewChange::Active);
        Ok(())
    });
    r.edit("animation/category/open", |project, args: OpenCategory| {
        let page = AnimationPage::of_mut(project)?;
        match args.open {
            true => page.closed.remove(&number_of(args.row)),
            false => page.closed.insert(number_of(args.row)),
        };
        emit(project, ViewChange::Filter);
        Ok(())
    });
    r.edit("animation/category/open-all", |project, args: OpenCategories| {
        let closed = match args.open {
            true => Default::default(),
            false => opened(project)?.clips().iter().map(|clip| category(clip)).collect(),
        };
        AnimationPage::of_mut(project)?.closed = closed;
        emit(project, ViewChange::Filter);
        Ok(())
    });
}

fn parse<T: DeserializeOwned>(args: &Json) -> Result<T> {
    serde_json::from_value(args.clone()).map_err(|error| AppError::invalid(error.to_string()))
}

#[derive(Deserialize)]
struct ModelArgs {
    kind: AnimatedKind,
    filter: String,
    exact: bool,
}

/// `animation/models`: the characters, or the objects and assets that were found so far. Cells: the name and its alias.
struct ModelList;

/// The names, each with its row. More assets are found while the list is shown, so their rows go by all files.
fn models(project: &Project, kind: AnimatedKind) -> Result<Vec<(u32, String)>> {
    let locator = &project.parts.get::<ProjectModel>()?.locator;
    if kind == AnimatedKind::Character {
        return Ok((0..).zip(characters(locator)).collect());
    }
    let found = &project.parts.get::<AnimationBank>()?.assets().names;
    let mut rows = BTreeMap::new();
    for (row, file) in (0..).zip(locator.list(FileKind::Assets).iter()) {
        let name = file.name.to_ascii_lowercase();
        if found.contains(&name) {
            rows.entry(name).or_insert(row);
        }
    }
    Ok(rows.into_iter().map(|(name, row)| (row, name)).collect())
}

fn alias_type(kind: AnimatedKind) -> AliasType {
    match kind {
        AnimatedKind::Character => AliasType::Characters,
        AnimatedKind::Asset => AliasType::Assets,
    }
}

impl ListSource for ModelList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: ModelArgs = parse(args)?;
        let aliases = &project.parts.get::<ProjectModel>()?.aliases;
        let filter = Filter::parse(&args.filter, args.exact);
        let of = alias_type(args.kind);
        let is_found = |(_, name): &(u32, String)| {
            filter.is_empty() || filter.matches(&Candidate::new(name).alias(aliases.name(of, name).unwrap_or_default()))
        };
        let rows = models(project, args.kind)?.into_iter().filter(is_found).map(|(row, _)| row).collect();
        Ok(ListContent { rows, docs: alias_doc(project, of).ok().into_iter().collect() })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: ModelArgs = parse(args)?;
        let aliases = &project.parts.get::<ProjectModel>()?.aliases;
        let open = opened(project).ok().filter(|open| AnimatedKind::from(open.character.kind) == args.kind);
        let models: HashMap<_, _> = models(project, args.kind)?.into_iter().collect();
        let row = |id: &u32| {
            let Some(name) = models.get(id) else { return ListRow::gone(*id) };
            let alias = aliases.name(alias_type(args.kind), name).unwrap_or_default().to_owned();
            let selected = open.is_some_and(|open| open.character.name.eq_ignore_ascii_case(name));
            ListRow { selected, active: selected, ..ListRow::new(*id, vec![name.clone(), alias]) }
        };
        Ok(ids.iter().map(row).collect())
    }

    /// The page opens a model, as one that a link asks for, because it may have to ask first.
    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let args: ModelArgs = parse(args)?;
        let Some(row) = selection.active else { return Ok(()) };
        match models(project, args.kind)?.into_iter().find(|(id, _)| *id == row) {
            Some((_, name)) => navigate(project, &["open", &name]),
            None => Ok(()),
        }
    }
}

/// Where the open model is in its list. Null without one.
fn model_row(project: &Project, (): ()) -> Result<Option<u32>> {
    let Ok(open) = opened(project) else { return Ok(None) };
    let models = models(project, open.character.kind.into())?;
    Ok(models.into_iter().find(|(_, name)| open.character.name.eq_ignore_ascii_case(name)).map(|(row, _)| row))
}

/// The rows of the categories have this bit, and those of the clips the clips' ids.
const CATEGORY: u32 = 1 << 31;

fn number_of(row: u32) -> i64 {
    i64::from(row & !CATEGORY)
}

/// The number in the first part of a name: 10 for `a010_003000`.
pub(super) fn category(clip: &ClipSource) -> i64 {
    let first = clip.name.split_once('_').and_then(|(first, _)| first.get(1..)?.parse().ok());
    first.unwrap_or(clip.animation_id / 1_000_000)
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "DismissWantedAnimations")]
struct DismissWanted {
    name: String,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OpenAnimationCategory")]
struct OpenCategory {
    row: u32,
    open: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OpenAnimationCategories")]
struct OpenCategories {
    open: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClipArgs {
    filter: String,
    exact: bool,
    /// Without the clips that nothing plays, unless there is work on them.
    used_only: bool,
    grouped: bool,
}

/// `animation/clip-list`: the clips of the open character. Cells of a clip: the name, its alias, `1` when it is new, `*` when its
/// work isn't saved or `+` when it isn't in the anibnd, the anibnd, how far its work is, its animation ID, and `1` when it has a time act.
/// Cells of a category: its name and the number of clips.
struct ClipList;

fn alias<'a>(project: &'a Project, open: &OpenCharacter, clip: &ClipSource) -> &'a str {
    let model = project.parts.get::<ProjectModel>().ok();
    model.and_then(|model| model.aliases.animation(Some(&open.character.name), &clip.name)).unwrap_or_default()
}

fn found<'a>(project: &Project, open: &'a OpenCharacter, args: &ClipArgs) -> Vec<&'a Arc<ClipSource>> {
    let filter = Filter::parse(&args.filter, args.exact);
    let is_found = |clip: &&Arc<ClipSource>| {
        let is_used = || open.is_used(clip.animation_id) || clip.is_new() || open.edited(clip.id).is_some();
        let matches = || filter.matches(&Candidate::new(&clip.name).alias(alias(project, open, clip)));
        (!args.used_only || is_used()) && (filter.is_empty() || matches())
    };
    open.clips().iter().filter(is_found).collect()
}

impl ListSource for ClipList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: ClipArgs = parse(args)?;
        let Ok(open) = opened(project) else { return Ok(ListContent { rows: Vec::new(), docs: Vec::new() }) };
        let clips = found(project, open, &args);
        let docs = vec![open.doc].into_iter().chain(alias_doc(project, AliasType::Animations).ok()).collect();
        if !args.grouped {
            return Ok(ListContent { rows: clips.iter().map(|clip| clip.id).collect(), docs });
        }
        let page = AnimationPage::of(project, open);
        let mut rows = Vec::with_capacity(clips.len());
        for (number, clips) in by_category(clips) {
            rows.push(CATEGORY | number as u32);
            if !page.is_some_and(|page| page.closed.contains(&number)) {
                rows.extend(clips.iter().map(|clip| clip.id));
            }
        }
        Ok(ListContent { rows, docs })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: ClipArgs = parse(args)?;
        let Ok(open) = opened(project) else { return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect()) };
        let (page, batch) = (AnimationPage::of(project, open), batch(project));
        let selected = open.selected().map(|clip| clip.id);
        let has_category = ids.iter().any(|id| id & CATEGORY != 0);
        let categories = if has_category { by_category(found(project, open, &args)) } else { BTreeMap::new() };
        let clips: HashMap<_, _> = open.clips().iter().map(|clip| (clip.id, clip)).collect();
        let row = |id: &u32| {
            if id & CATEGORY != 0 {
                let Some(clips) = categories.get(&number_of(*id)) else { return ListRow::gone(*id) };
                let name = clips[0].name.split('_').next().unwrap_or_default().to_owned();
                let is_open = !page.is_some_and(|page| page.closed.contains(&number_of(*id)));
                return ListRow {
                    open: Some(is_open),
                    heading: true,
                    ..ListRow::new(*id, vec![name, clips.len().to_string()])
                };
            }
            let Some(clip) = clips.get(id) else { return ListRow::gone(*id) };
            let state = open.state(clip.id);
            let mark = match state {
                state if state.is_unsaved => "*",
                state if state.is_unexported => "+",
                _ => "",
            };
            let flag = |on: bool| if on { "1".to_owned() } else { String::new() };
            let cells = vec![
                clip.name.clone(),
                alias(project, open, clip).to_owned(),
                flag(clip.is_new()),
                mark.to_owned(),
                clip.binder.as_str().to_owned(),
                open.character.format.words.get(state_text(open, clip)).to_owned(),
                clip.animation_id.to_string(),
                flag(open.time_acts.events(clip.animation_id).is_some()),
            ];
            ListRow {
                selected: selected == Some(clip.id) || batch.contains(&clip.id),
                active: selected == Some(clip.id),
                depth: u8::from(args.grouped),
                ..ListRow::new(*id, cells)
            }
        };
        Ok(ids.iter().map(row).collect())
    }

    /// The active clip is the one that plays. Several are the batch.
    fn select(&self, project: &mut Project, _: &Json, selection: ListSelection) -> Result<()> {
        let ids: Vec<_> = selection.ids.into_iter().filter(|id| id & CATEGORY == 0).collect();
        let selected = opened(project)?.selected().map(|clip| clip.id);
        // The one that was selected before is the first of several
        let mut picked = match selection.mode {
            SelectMode::Replace => Vec::new(),
            SelectMode::Add | SelectMode::Toggle => {
                let batch = batch(project);
                if batch.is_empty() {
                    selected.into_iter().collect()
                } else {
                    batch
                }
            }
        };
        for id in ids {
            match picked.iter().position(|picked| *picked == id) {
                Some(at) if selection.mode == SelectMode::Toggle => drop(picked.remove(at)),
                Some(_) => {}
                None => picked.push(id),
            }
        }
        // What was only taken out of several doesn't play
        let active = selection.active.or(selected).filter(|clip| picked.contains(clip)).or(picked.last().copied());
        let page = AnimationPage::of_mut(project)?;
        page.batch = if picked.len() < 2 { Vec::new() } else { picked };
        emit(project, ViewChange::Selection);
        select_clip(project, active)
    }
}

fn by_category(clips: Vec<&Arc<ClipSource>>) -> BTreeMap<i64, Vec<&Arc<ClipSource>>> {
    let mut categories = BTreeMap::<_, Vec<_>>::new();
    for clip in clips {
        categories.entry(category(clip)).or_default().push(clip);
    }
    categories
}

/// What the page shows about the clips beside their list.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "AnimationClipsState")]
#[serde(rename_all = "camelCase")]
struct ClipsState {
    count: usize,
    /// Those that were picked together: none, or at least two.
    batch: Vec<u32>,
    /// Whether the time acts or the behaviors could be read. Otherwise every clip counts as used.
    knows_use: bool,
    selected: Option<SelectedClip>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "SelectedAnimationClip")]
#[serde(rename_all = "camelCase")]
struct SelectedClip {
    id: u32,
    name: String,
    binder: String,
    /// How far the work on it is, as a text.
    state: String,
    is_new: bool,
    /// There is work on it, saved or not.
    edited: bool,
    has_time_act: bool,
}

/// Null without an open character.
fn clips_state(project: &Project, (): ()) -> Result<Option<ClipsState>> {
    let Ok(open) = opened(project) else { return Ok(None) };
    let selected = open.selected().map(|clip| SelectedClip {
        id: clip.id,
        name: clip.name.clone(),
        binder: clip.binder.as_str().to_owned(),
        state: open.character.format.words.get(state_text(open, clip)).to_owned(),
        is_new: clip.is_new(),
        edited: open.edited(clip.id).is_some(),
        has_time_act: open.time_acts.events(clip.animation_id).is_some(),
    });
    let knows_use = !open.time_acts.is_empty() || open.character.behavior_clips.is_some();
    Ok(Some(ClipsState { count: open.clips().len(), batch: batch(project), knows_use, selected }))
}

/// The key of a text about how far the work on a clip is.
pub(super) fn state_text(open: &OpenCharacter, clip: &ClipSource) -> &'static str {
    let (state, is_new) = (open.state(clip.id), clip.is_new());
    match (state.is_unsaved, state.is_unexported) {
        (true, _) if is_new => "ANIM_Clip_State_New",
        (true, _) => "ANIM_Clip_State_Edited",
        (_, true) if is_new => "ANIM_Clip_State_New_Not_Exported",
        (_, true) => "ANIM_Clip_State_Not_Exported",
        _ if state.is_edited => "ANIM_Clip_State_Exported",
        _ => "ANIM_Clip_State_Saved",
    }
}
