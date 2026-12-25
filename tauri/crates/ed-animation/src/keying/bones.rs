//! The skeleton as a tree, and which of its bones are worked on and seen.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use sb_contract::event::ViewChange;
use sb_contract::list::{ListContent, ListRow, ListSelection, ListSource, SelectMode};
use sb_contract::{Project, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use sb_edit::Edit;
use sb_resources::animation_data::SkeletonData;
use serde::Deserialize;
use serde_json::Value as Json;
use ts_rs::TS;

use super::{emit, hidden_bones, selected_bones, Keying, Tracks, ROOT};
use crate::bank::{decoded_clip, opened};

pub(super) fn register(r: &mut Registry) {
    r.list("animation/bone-tree", Arc::new(BoneTree));
    r.query("animation/bones/selected", |project, (): ()| Ok(selected_bones(project)));
    r.query("animation/bones/hidden", |project, (): ()| Ok(hidden_bones(project)));
    r.edit("animation/bones/select", |project, args: SelectBone| select(project, args.bone, args.add));
    r.edit("animation/bones/open", |project, args: OpenBone| {
        let closed = &mut Keying::of_mut(project)?.closed;
        if args.open {
            closed.remove(&args.bone);
        } else {
            closed.insert(args.bone);
        }
        emit(project, ViewChange::Filter);
        Ok(())
    });
    r.edit("animation/bones/hide", hide);
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "SelectAnimationBone")]
struct SelectBone {
    /// Its place in the skeleton. -2 is the root motion and -1 is none.
    bone: i32,
    /// To those that are selected, or out of them.
    add: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OpenAnimationBone")]
struct OpenBone {
    bone: i32,
    open: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "HideAnimationBones")]
struct HideBones {
    /// Null for all.
    bone: Option<i32>,
    /// Also those under it.
    below: bool,
    hidden: bool,
}

/// The root motion is only selected by itself.
pub(super) fn select(project: &mut Project, bone: i32, add: bool) -> Result<()> {
    project.take_back()?;
    let count = opened(project)?.character.skeleton().bones.len() as i32;
    let bones = &mut Keying::of_mut(project)?.bones;
    let is_bone = (0..count).contains(&bone);
    if add && is_bone && bones.first().is_some_and(|first| *first >= 0) {
        // Out of it, the one before is the main one again
        match bones.iter().position(|other| *other == bone) {
            Some(at) => drop(bones.remove(at)),
            None => bones.push(bone),
        }
    } else {
        *bones = if is_bone || bone == ROOT { vec![bone] } else { Vec::new() };
    }
    emit(project, ViewChange::Selection);
    Ok(())
}

fn hide(project: &mut Project, args: HideBones) -> Result<()> {
    let character = opened(project)?.character.clone();
    let skeleton = character.skeleton();
    let bones: BTreeSet<i32> = match args.bone {
        None => (0..skeleton.bones.len() as i32).collect(),
        Some(bone) if args.below => with_those_below(&Tree::new(skeleton), bone),
        Some(bone) => [bone].into(),
    };
    let hidden = &mut Keying::of_mut(project)?.hidden;
    if args.hidden {
        hidden.extend(bones);
    } else {
        hidden.retain(|bone| !bones.contains(bone));
    }
    emit(project, ViewChange::Filter);
    Ok(())
}

struct Tree {
    roots: Vec<i32>,
    children: Vec<Vec<i32>>,
}

impl Tree {
    fn new(skeleton: &SkeletonData) -> Self {
        let count = skeleton.bones.len();
        let mut tree = Self { roots: Vec::new(), children: vec![Vec::new(); count] };
        for (index, bone) in skeleton.bones.iter().enumerate() {
            let parent = bone.parent.filter(|parent| *parent < count && *parent != index);
            match parent {
                Some(parent) => tree.children[parent].push(index as i32),
                None => tree.roots.push(index as i32),
            }
        }
        tree
    }

    fn below(&self, bone: i32) -> &[i32] {
        usize::try_from(bone).ok().and_then(|bone| self.children.get(bone)).map_or(&[], Vec::as_slice)
    }

    /// The bones that are seen, with their depths.
    fn shown(&self, closed: Option<&BTreeSet<i32>>) -> Vec<(i32, u8)> {
        let mut shown = Vec::with_capacity(self.children.len());
        let mut next: Vec<_> = self.roots.iter().rev().map(|bone| (*bone, 0_u8)).collect();
        while let Some((bone, depth)) = next.pop() {
            shown.push((bone, depth));
            if !closed.is_some_and(|closed| closed.contains(&bone)) {
                next.extend(self.below(bone).iter().rev().map(|child| (*child, depth.saturating_add(1))));
            }
        }
        shown
    }
}

fn with_those_below(tree: &Tree, bone: i32) -> BTreeSet<i32> {
    let mut bones = BTreeSet::new();
    let mut next = vec![bone];
    while let Some(bone) = next.pop() {
        if bones.insert(bone) {
            next.extend(tree.below(bone));
        }
    }
    bones
}

#[derive(Debug, Deserialize)]
struct TreeArgs {
    filter: String,
    exact: bool,
}

/// The root motion and then the bones. The cells are the name, and "1" for one with keys, for one that the clip doesn't move, and
/// for a hidden one. With a filter it has no levels.
struct BoneTree;

/// The rows have whole numbers from 0.
const fn row_of(bone: i32) -> u32 {
    if bone == ROOT {
        0
    } else {
        bone as u32 + 1
    }
}

const fn bone_of(row: u32) -> i32 {
    if row == 0 {
        ROOT
    } else {
        row as i32 - 1
    }
}

impl ListSource for BoneTree {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: TreeArgs = serde_json::from_value(args.clone())?;
        let Ok(open) = opened(project) else { return Ok(ListContent { rows: Vec::new(), docs: Vec::new() }) };
        let skeleton = open.character.skeleton();
        let mut rows = vec![row_of(ROOT)];
        if args.filter.is_empty() {
            let closed = Keying::of(project, open).map(|keying| &keying.closed);
            rows.extend(Tree::new(skeleton).shown(closed).iter().map(|(bone, _)| row_of(*bone)));
        } else {
            let filter = Filter::parse(&args.filter, args.exact);
            let found = skeleton.bones.iter().enumerate();
            let found = found.filter(|(_, bone)| filter.matches(&Candidate::new(&bone.name)));
            rows.extend(found.map(|(index, _)| row_of(index as i32)));
        }
        Ok(ListContent { rows, docs: vec![open.doc] })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: TreeArgs = serde_json::from_value(args.clone())?;
        let Ok(open) = opened(project) else { return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect()) };
        let skeleton = open.character.skeleton();
        let clip = open.selected().and_then(|clip| decoded_clip(open, clip.id).ok().flatten());
        let tracks = clip.as_ref().map(|clip| Tracks::new(open, clip));
        let tree = Tree::new(skeleton);
        let depths: HashMap<_, _> =
            if args.filter.is_empty() { tree.shown(None).into_iter().collect() } else { Default::default() };
        let (keying, selected) = (Keying::of(project, open), selected_bones(project));

        let row = |id: &u32| {
            let bone = bone_of(*id);
            let name = match usize::try_from(bone) {
                Ok(index) => match skeleton.bones.get(index) {
                    Some(bone) => bone.name.to_string(),
                    None => return ListRow::gone(*id),
                },
                Err(_) => open.character.format.words.get("ANIM_Bones_Root").to_owned(),
            };
            let track = tracks.as_ref().and_then(|tracks| tracks.of(bone));
            let has_keys =
                clip.as_ref().zip(track).is_some_and(|(clip, track)| clip.active().keys.contains_key(&track));
            let is_hidden = keying.is_some_and(|keying| keying.hidden.contains(&bone));
            let flag = |on: bool| if on { "1".to_owned() } else { String::new() };
            let is_parent = args.filter.is_empty() && !tree.below(bone).is_empty();
            let is_open = !keying.is_some_and(|keying| keying.closed.contains(&bone));
            ListRow {
                depth: depths.get(&bone).copied().unwrap_or_default(),
                open: is_parent.then_some(is_open),
                selected: selected.contains(&bone),
                active: selected.first() == Some(&bone),
                ..ListRow::new(
                    *id,
                    vec![name, flag(has_keys), flag(tracks.is_some() && track.is_none()), flag(is_hidden)],
                )
            }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, _: &Json, selection: ListSelection) -> Result<()> {
        let active = selection.active;
        let bones = selection.ids.into_iter().filter(|id| Some(*id) != active).chain(active).map(bone_of);
        match selection.mode {
            SelectMode::Toggle => {
                for bone in bones {
                    select(project, bone, true)?;
                }
                Ok(())
            }
            SelectMode::Add => select_all(project, bones, true),
            SelectMode::Replace => select_all(project, bones, false),
        }
    }
}

/// Selects several, of which the last is the main one. With `add` those that are selected stay.
pub(super) fn select_all(project: &mut Project, bones: impl IntoIterator<Item = i32>, add: bool) -> Result<()> {
    let mut is_first = !add;
    for bone in bones {
        if is_first || !selected_bones(project).contains(&bone) {
            select(project, bone, !is_first)?;
        }
        is_first = false;
    }
    Ok(())
}
