//! Clips, selectors and state machines: adding an animation, copies and deletions.

use std::collections::BTreeMap;

use sb_contract::props::Choice;
use sb_contract::Result;
use sb_project::project_model::ProjectModel;
use sb_settings::Localization;

use super::super::objects::animations;
use super::super::Shown;
use super::forms::{BehaviorFormOffer, BehaviorFormTone, Page, Values};
use super::Made;
use crate::behavior_core::{category_size, Behavior, CharacterAnimations};
use crate::behavior_ops::{AnimationName, BehaviorEdit, Duplicate, Placement};
use crate::doc_model::{gone, Place};

const SELECTOR: &str = "CustomManualSelectorGenerator";
const CLIP: &str = "hkbClipGenerator";

impl Shown<'_> {
    pub(crate) fn game(&self) -> Result<sb_contract::ProjectType> {
        Ok(self.project.parts.get::<ProjectModel>()?.descriptor.project_type)
    }

    /// What there is for an animation of the character: a time act entry and a file. `None` as long as that isn't known.
    pub(super) fn animation_status(&self, category: i64, id: i64, name: &str) -> Option<(String, bool)> {
        let known = animations(self)?;
        let act = known.time_act(category * category_size(self.game().ok()?) + id);
        let words = |key: &str, arguments: &[&str]| super::super::text(self.project, key, arguments);
        let act_words = act.map_or_else(
            || words("HAVOK_AnimationRow_No_Time_Act", &[]),
            |act| words("HAVOK_AnimationRow_Time_Act", &[act]),
        );
        let has_file = CharacterAnimations::has_file(&known, name);
        let file = words(if has_file { "HAVOK_AnimationRow_File" } else { "HAVOK_AnimationRow_No_File" }, &[]);
        Some((format!("{act_words}  ·  {file}"), act.is_some() && has_file))
    }
}

/// The highest category that a game can have.
fn categories(shown: &Shown) -> (i64, i64) {
    (0, shown.game().map_or(999, AnimationName::last_category))
}

/// The field for the category of a new clip, and what comes of it.
fn category(page: &mut Page, values: &Values, selector: &Place, tip: &str) {
    let (shown, behavior) = (page.shown, page.shown.behavior());
    let free = behavior.free_category(selector);
    let (low, high) = categories(shown);
    let default = free.clamp(low, high);
    let category = page.number(values, "category", "HAVOK_BehaviorActions_Category", default, (low, high));
    page.tip_of(tip);

    let mut used = BTreeMap::new();
    for clip in behavior.clips_of(selector) {
        if let Some(category) = behavior.clip_category(&clip) {
            used.entry(category).or_insert(clip);
        }
    }
    if !used.is_empty() {
        let mut some = used.keys().take(24).map(i64::to_string).collect::<Vec<_>>().join(", ");
        if used.len() > 24 {
            some += " …";
        }
        page.muted("HAVOK_Hint_Categories_Used", &[&used.len().to_string(), &some]);
        page.tip_of("HAVOK_Hint_Categories_Used_TT");
    }
    if let Some(clip) = used.get(&category) {
        let words = [category.to_string(), behavior.text(clip, "name").to_owned()];
        let said = page.words("HAVOK_Hint_Category_Taken", &[&words[0], &words[1]]);
        let offer = BehaviorFormOffer {
            key: "category".to_owned(),
            value: free.to_string(),
            label: page.words("HAVOK_Hint_Use", &[&free.to_string()]),
            tip: page.words("HAVOK_Hint_Use_Category_TT", &[]),
        };
        page.offer(said, offer);
    }

    let id = i64::from(behavior.int(selector, "animId"));
    let Ok(game) = shown.game() else { return };
    let name = AnimationName::of(game, category).with_id(id);
    page.plain("HAVOK_BehaviorActions_New_Clip", &[&name]);
    if let Some((words, is_there)) = shown.animation_status(category, id, &name) {
        page.line(if is_there { BehaviorFormTone::Good } else { BehaviorFormTone::Warning }, words);
    }
}

pub(super) fn add_animation(page: &mut Page, values: &Values, selector: &Place) {
    page.plain("HAVOK_BehaviorActions_Selector", &[&page.shown.behavior().outline_label(selector)]);
    category(page, values, selector, "HAVOK_BehaviorActions_Category_TT");
}

fn category_of(shown: &Shown, values: &Values, selector: &Place) -> Result<i64> {
    let free = shown.behavior().free_category(selector);
    values.number(shown, "category", free, categories(shown))
}

pub(super) fn apply_animation(
    shown: &Shown,
    edit: &mut BehaviorEdit,
    values: &Values,
    selector: &Place,
) -> Result<Made> {
    let category = category_of(shown, values, selector)?;
    edit.run(|op| op.add_animation(selector, category, None)).map(Made::Object)
}

/// Which of several places a copy is for. The first one, unless the user chose another.
fn chosen<'p>(values: &Values, key: &str, places: &'p [Place], shown: &Shown) -> Option<&'p Place> {
    let id = values.index(key);
    places.iter().find(|place| i64::from(shown.id(place)) == i64::from(id)).or(places.first())
}

pub(super) fn duplicate(page: &mut Page, values: &Values, object: &Place) {
    let (shown, behavior) = (page.shown, page.shown.behavior());
    let class = behavior.class_name(object);
    page.form.title = shown.title(match class {
        SELECTOR => "HAVOK_BehaviorActions_Duplicate_Selector",
        CLIP => "HAVOK_BehaviorActions_Duplicate_Clip",
        _ => "HAVOK_BehaviorActions_Duplicate_State_Machine",
    });
    page.plain("HAVOK_BehaviorActions_Object", &[&behavior.outline_label(object)]);
    match class {
        CLIP => duplicate_clip(page, values, object),
        _ => duplicate_generator(page, values, object),
    }
}

fn duplicate_clip(page: &mut Page, values: &Values, clip: &Place) {
    let (shown, behavior) = (page.shown, page.shown.behavior());
    let selectors: Vec<_> = behavior.clip_selectors(clip).cloned().collect();
    let Some(selector) = chosen(values, "selector", &selectors, shown) else {
        let reason = page.words("HAVOK_BehaviorActions_Clip_No_Selector", &[]);
        return page.blocked("HAVOK_BehaviorActions_Cannot_Duplicate", &[&reason]);
    };
    if selectors.len() > 1 {
        let choice =
            |place: &Place| Choice { value: shown.id(place).to_string(), label: behavior.outline_label(place) };
        let options = selectors.iter().map(choice).collect();
        page.choice("selector", "HAVOK_BehaviorActions_Selector_Combo", shown.id(selector).to_string(), options);
    } else {
        page.plain("HAVOK_BehaviorActions_Selector", &[&behavior.outline_label(selector)]);
    }
    category(page, values, selector, "HAVOK_BehaviorActions_Duplicate_Clip_Category_TT");
}

/// Where a copy can go, and why it can't be at another place that has the object.
fn placements(behavior: Behavior, object: &Place) -> (Vec<Placement>, Option<Placement>) {
    let is_place = |placement: &Placement| !matches!(placement, Placement::Unsupported { .. });
    let (places, others): (Vec<_>, Vec<_>) = behavior.placements(object).into_iter().partition(is_place);
    (places, others.into_iter().next())
}

/// The place that the user chose, or the first.
fn placement(values: &Values, places: Vec<Placement>) -> Option<(usize, Placement)> {
    let at = usize::try_from(values.index("placement")).ok().filter(|at| *at < places.len()).unwrap_or(0);
    places.into_iter().nth(at).map(|place| (at, place))
}

fn copy_of(name: &str) -> String {
    format!("{name}_Copy")
}

/// The name for the copy of the state that has it.
fn state_name(behavior: Behavior, placement: &Placement) -> String {
    match placement {
        Placement::State { state, .. } => copy_of(behavior.text(state, "name")),
        _ => String::new(),
    }
}

fn duplicate_generator(page: &mut Page, values: &Values, object: &Place) {
    let (shown, behavior) = (page.shown, page.shown.behavior());
    let words = shown.project.shared.get::<Localization>();
    let (places, unsupported) = placements(behavior, object);
    let options: Vec<_> = (0..places.len())
        .zip(&places)
        .map(|(at, place)| Choice { value: at.to_string(), label: place.text(behavior, &words) })
        .collect();
    let unsupported = unsupported.map(|place| place.text(behavior, &words));
    let Some((at, place)) = placement(values, places) else {
        let reason = unsupported.unwrap_or_else(|| page.words("HAVOK_BehaviorActions_Error_Not_Referenced", &[]));
        return page.blocked("HAVOK_BehaviorActions_Cannot_Duplicate", &[&reason]);
    };
    if options.len() > 1 {
        page.choice("placement", "HAVOK_BehaviorActions_Placement", at.to_string(), options);
    } else {
        page.line(BehaviorFormTone::Muted, place.text(behavior, &words));
    }
    if let Some(reason) = unsupported {
        page.muted("HAVOK_BehaviorActions_Some_Placements_Unsupported", &[&reason]);
    }
    page.text(values, "name", "HAVOK_BehaviorActions_Name_Hint", &copy_of(behavior.text(object, "name")));
    if behavior.class_name(object) == SELECTOR {
        let old = i64::from(behavior.int(object, "animId"));
        let id = page.number(values, "animation", "HAVOK_BehaviorActions_Animation_ID", old, ANIMATIONS);
        page.tip_of("HAVOK_BehaviorActions_Animation_ID_TT");
        if id == old {
            page.warning("HAVOK_NewAction_Same_Anim_Id", &[]);
        } else {
            page.muted("HAVOK_BehaviorActions_Retarget_Clips", &[&id.to_string()]);
            animation_users(page, id);
        }
    }
    if let Placement::State { machine, .. } = &place {
        page.text(values, "state", "HAVOK_BehaviorActions_New_State_Name", &state_name(behavior, &place));
        new_state_id(page, machine);
    } else {
        page.muted("HAVOK_BehaviorActions_Appended_To_List", &[]);
    }
    page.check(values, "shared", "HAVOK_BehaviorActions_Copy_Shared", false);
    page.tip_of("HAVOK_BehaviorActions_Copy_Shared_TT");
}

/// Which ids an animation can have.
pub(super) const ANIMATIONS: (i64, i64) = (0, i32::MAX as i64);

/// How many selectors have an animation id that a new one is to get.
pub(super) fn animation_users(page: &mut Page, id: i64) {
    let users = page.shown.behavior().count_selectors(id);
    if users > 0 {
        page.warning("HAVOK_NewAction_Anim_Id_Used", &[&users.to_string()]);
    }
}

/// The id that a new state gets, and those that there are.
pub(super) fn new_state_id(page: &mut Page, machine: &Place) {
    let behavior = page.shown.behavior();
    page.muted("HAVOK_BehaviorActions_New_State_ID", &[&behavior.free_state_id(machine).to_string()]);
    let ids: Vec<_> = behavior.state_names(machine).map(|(id, _)| id).collect();
    if let Some(last) = ids.iter().max() {
        page.muted("HAVOK_Hint_State_IDs", &[&ids.len().to_string(), &last.to_string()]);
        page.tip_of("HAVOK_Hint_State_IDs_TT");
    }
}

pub(super) fn apply_duplicate(shown: &Shown, edit: &mut BehaviorEdit, values: &Values, object: &Place) -> Result<Made> {
    let behavior = shown.behavior();
    if behavior.class_name(object) == CLIP {
        let selectors: Vec<_> = behavior.clip_selectors(object).cloned().collect();
        let selector = chosen(values, "selector", &selectors, shown).ok_or_else(gone)?;
        let category = category_of(shown, values, selector)?;
        return edit.run(|op| op.add_animation(selector, category, Some(object))).map(Made::Object);
    }
    let (_, place) = placement(values, placements(behavior, object).0).ok_or_else(gone)?;
    let name = values.text("name", &copy_of(behavior.text(object, "name")));
    let state_name = values.text("state", &state_name(behavior, &place));
    let animation = match behavior.class_name(object) {
        SELECTOR => Some(values.number(shown, "animation", i64::from(behavior.int(object, "animId")), ANIMATIONS)?),
        _ => None,
    };
    let copy = Duplicate {
        name: &name,
        state_name: &state_name,
        copy_shared: values.is("shared", false),
        animation,
        category: None,
    };
    edit.run(|op| op.duplicate(object, &place, &copy)).map(Made::Object)
}

/// So many of the objects to delete are named.
const NAMED: usize = 8;

pub(super) fn delete(page: &mut Page, objects: &[Place]) {
    let (shown, behavior) = (page.shown, page.shown.behavior());
    page.form.is_deletion = true;
    let count = objects.len().to_string();
    let label = |object: &Place| behavior.outline_label(object);
    if let [object] = objects {
        page.form.title = shown.title(match behavior.class_name(object) {
            SELECTOR => "HAVOK_BehaviorActions_Delete_Selector",
            CLIP => "HAVOK_BehaviorActions_Delete_Clip",
            _ => "HAVOK_BehaviorActions_Delete_State_Machine",
        });
        page.plain("HAVOK_BehaviorActions_Object", &[&label(object)]);
    } else {
        let title = page.words("HAVOK_BehaviorActions_Delete_Selected", &[&count]);
        page.form.title = title.trim_end_matches('.').to_owned();
        page.plain("HAVOK_BehaviorActions_Objects", &[&count]);
        for object in objects.iter().take(NAMED) {
            page.line(BehaviorFormTone::Muted, label(object));
        }
        if objects.len() > NAMED {
            page.muted("HAVOK_BehaviorActions_And_More", &[&(objects.len() - NAMED).to_string()]);
        }
    }
    let words = shown.project.shared.get::<Localization>();
    match behavior.describe_delete_generators(objects, &words) {
        Ok(deletion) => {
            page.notes(deletion.notes(behavior, &words));
            page.muted("HAVOK_BehaviorActions_Delete_Undo_Note", &[]);
        }
        Err(reason) => page.blocked("HAVOK_BehaviorActions_Cannot_Delete", &[&reason.message]),
    }
}
