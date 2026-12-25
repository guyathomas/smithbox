//! States: copies, transitions, and new actions like one that is there.

use sb_contract::props::Choice;
use sb_contract::Result;

use super::super::{text, BehaviorContents, Shown};
use super::forms::{BehaviorFormTone, Page, Values};
use super::generators::{animation_users, new_state_id, ANIMATIONS};
use super::Made;
use crate::behavior_core::Behavior;
use crate::behavior_ops::{AnimationName, BehaviorEdit, Event, NewAction, Placement};
use crate::doc_model::{gone, Place};

const NONE: &str = "-1";

fn machine_of(behavior: Behavior, state: &Place) -> Option<Place> {
    behavior.symbols.parents(state).find(|parent| behavior.class_name(parent) == "hkbStateMachine").cloned()
}

fn copy_name(shown: &Shown, values: &Values, state: &Place) -> String {
    values.text("name", &format!("{}_Copy", shown.behavior().text(state, "name")))
}

pub(super) fn clone(page: &mut Page, values: &Values, state: &Place) {
    let behavior = page.shown.behavior();
    page.plain("HAVOK_BehaviorActions_State", &[&behavior.outline_label(state)]);
    let Some(machine) = machine_of(behavior, state) else {
        return page.blocked("HAVOK_BehaviorActions_Error_No_State_Machine", &[]);
    };
    page.text(values, "name", "HAVOK_BehaviorActions_New_State_Name", &copy_name(page.shown, values, state));
    page.check(values, "shared", "HAVOK_BehaviorActions_Copy_Shared", false);
    page.tip_of("HAVOK_BehaviorActions_Copy_Shared_TT");
    new_state_id(page, &machine);
}

pub(super) fn apply_clone(shown: &Shown, edit: &mut BehaviorEdit, values: &Values, state: &Place) -> Result<Made> {
    let machine = machine_of(shown.behavior(), state).ok_or_else(gone)?;
    let name = copy_name(shown, values, state);
    edit.run(|op| op.clone_state(&machine, state, &name, values.is("shared", false))).map(Made::Object)
}

/// A new transition in a state machine.
pub(super) struct Transition {
    machine: Place,
    /// `None` for one from any state.
    from: Option<Place>,
    to: Option<Place>,
}

/// The event that is chosen, or the name for a new one.
fn event_of(name: &str, values: &Values, is_new: bool) -> (Option<String>, i32) {
    let new = is_new.then(|| values.text("event-name", name));
    (new, values.index("event"))
}

fn event((new, known): &(Option<String>, i32)) -> Event<'_> {
    new.as_deref().map_or(Event::Known(*known), Event::New)
}

/// The fields for an event: one that is there or a new one. Gives whether there is one.
fn event_fields(page: &mut Page, values: &Values, is_new: bool, name: &str) -> bool {
    if page.check(values, "new-event", "HAVOK_BehaviorActions_New_Event", is_new) {
        page.text(values, "event-name", "HAVOK_BehaviorActions_Event_Name", name);
        return true;
    }
    page.name(values, "event", BehaviorContents::Events).is_some()
}

impl Transition {
    /// By the ids of the state machine and of the two states. The first can be left out when there is a state.
    pub fn of(shown: &Shown, ids: [Option<u32>; 3]) -> Result<Self> {
        let [machine, from, to] = ids.map(|id| id.map(|id| shown.get(id)).transpose());
        let (from, to) = (from?, to?);
        let of_state = || machine_of(shown.behavior(), from.as_ref().or(to.as_ref())?);
        let machine = machine?.or_else(of_state).ok_or_else(gone)?;
        Ok(Self { machine, from, to })
    }

    fn states(&self, shown: &Shown) -> Vec<Place> {
        shown.behavior().states(&self.machine).collect()
    }

    fn from(&self, shown: &Shown, values: &Values) -> Option<Place> {
        match values.text("from", "").as_str() {
            "" => self.from.clone(),
            chosen => self.states(shown).into_iter().find(|state| shown.id(state).to_string() == chosen),
        }
    }

    fn to(&self, shown: &Shown, values: &Values) -> Option<Place> {
        let chosen = values.text("to", "");
        let states = self.states(shown);
        let found = states.iter().find(|state| shown.id(state).to_string() == chosen);
        found.or(self.to.as_ref()).or(states.first()).cloned()
    }

    pub fn describe(&self, page: &mut Page, values: &Values) {
        let (shown, behavior) = (page.shown, page.shown.behavior());
        page.plain("HAVOK_BehaviorActions_State_Machine", &[&behavior.outline_label(&self.machine)]);
        let choice = |state: &Place| Choice {
            value: shown.id(state).to_string(),
            label: format!("{} [id {}]", behavior.text(state, "name"), behavior.int(state, "stateId")),
        };
        let states: Vec<_> = self.states(shown).iter().map(choice).collect();
        let any = Choice { value: NONE.to_owned(), label: page.words("HAVOK_BehaviorActions_Any_State", &[]) };
        let id = |state: Option<Place>| state.map_or(NONE.to_owned(), |state| shown.id(&state).to_string());

        let from = std::iter::once(any).chain(states.iter().cloned()).collect();
        page.choice("from", "HAVOK_BehaviorActions_From", id(self.from(shown, values)), from);
        page.tip_of("HAVOK_BehaviorActions_From_TT");
        event_fields(page, values, false, "");
        page.choice("to", "HAVOK_BehaviorActions_To", id(self.to(shown, values)), states);
    }

    pub fn apply(&self, shown: &Shown, edit: &mut BehaviorEdit, values: &Values) -> Result<Made> {
        let from = self.from(shown, values);
        let to = shown.behavior().int(&self.to(shown, values).ok_or_else(gone)?, "stateId");
        let chosen = event_of("", values, values.is("new-event", false));
        edit.run(|op| op.add_transition(&self.machine, from.as_ref(), event(&chosen), to))?;
        Ok(Made::Object(from.unwrap_or_else(|| self.machine.clone())))
    }
}

/// The names that a new action gets when the user enters none.
struct ActionNames {
    state: String,
    selector: String,
}

impl ActionNames {
    fn of(shown: &Shown, values: &Values, state: &Place, selector: &Place) -> Self {
        let name = |key: &str, of: &Place| values.text(key, &format!("{}_New", shown.behavior().text(of, "name")));
        Self { state: name("state", state), selector: name("name", selector) }
    }

    fn event(&self) -> String {
        format!("W_{}", self.state)
    }
}

pub(super) fn new_action(page: &mut Page, values: &Values, object: &Place) {
    let (shown, behavior) = (page.shown, page.shown.behavior());
    let Some(state) = behavior.template_state(object) else {
        return page.blocked("HAVOK_NewAction_Error_No_State_Selected", &[]);
    };
    let (selector, machine) = match behavior.state_selector(&state) {
        Ok((selector, Placement::State { machine, .. })) => (selector, machine),
        Ok(_) => return page.blocked("HAVOK_NewAction_Error_No_State_Selected", &[]),
        Err(class) => return page.blocked("HAVOK_NewAction_Error_Not_Selector", &[class]),
    };
    let old = i64::from(behavior.int(&selector, "animId"));
    let name = |place: &Place| behavior.text(place, "name");

    page.heading("HAVOK_NewAction_Template_Header", &[]);
    let id = behavior.int(&state, "stateId").to_string();
    page.plain("HAVOK_NewAction_Template_State", &[name(&state), &id]);
    page.plain("HAVOK_NewAction_Template_Machine", &[name(&machine)]);
    page.plain("HAVOK_NewAction_Template_Selector", &[name(&selector), &old.to_string()]);

    page.heading("HAVOK_NewAction_New_Header", &[]);
    let names = ActionNames::of(shown, values, &state, &selector);
    page.text(values, "state", "HAVOK_NewAction_State_Name_Hint", &names.state);
    let free = behavior.free_state_id(&machine).to_string();
    page.tip(page.words("HAVOK_NewAction_State_Name_TT", &[&free]));
    new_state_id(page, &machine);
    page.text(values, "name", "HAVOK_NewAction_Selector_Name_Hint", &names.selector);
    page.tip_of("HAVOK_NewAction_Selector_Name_TT");
    let id = page.number(values, "animation", "HAVOK_BehaviorActions_Animation_ID", old, ANIMATIONS);
    page.tip_of("HAVOK_NewAction_Anim_Id_TT");
    if id == old {
        page.warning("HAVOK_NewAction_Same_Anim_Id", &[]);
    } else {
        animation_users(page, id);
    }
    // Whether there is something to play for each category
    for clip in behavior.clips_of(&selector) {
        let Some(parts) = AnimationName::parse(behavior.text(&clip, "animationName")) else { continue };
        let animation = parts.with_id(id);
        let status = shown.animation_status(parts.category, id, &animation);
        let line = status.map_or_else(|| animation.clone(), |(status, _)| format!("{animation}:  {status}"));
        page.line(BehaviorFormTone::Muted, line);
    }

    page.heading("HAVOK_NewAction_Transition_Header", &[]);
    let has_transition = page.check(values, "wildcard", "HAVOK_NewAction_Add_Wildcard", true);
    page.tip_of("HAVOK_NewAction_Add_Wildcard_TT");
    if has_transition {
        page.heading("HAVOK_NewAction_Event_Header", &[]);
        event_fields(page, values, true, &names.event());
        page.muted("HAVOK_NewAction_Event_Script_Note", &[]);
    }
}

pub(super) fn apply_action(shown: &Shown, edit: &mut BehaviorEdit, values: &Values, object: &Place) -> Result<Made> {
    let behavior = shown.behavior();
    let state = behavior.template_state(object).ok_or_else(gone)?;
    let (selector, _) = behavior.state_selector(&state).map_err(|_| gone())?;
    let names = ActionNames::of(shown, values, &state, &selector);
    let animation = values.number(shown, "animation", i64::from(behavior.int(&selector, "animId")), ANIMATIONS)?;
    let chosen = event_of(&names.event(), values, values.is("new-event", true));
    let has_transition = values.is("wildcard", true);
    let new = NewAction {
        state_name: &names.state,
        selector_name: &names.selector,
        animation,
        event: has_transition.then(|| event(&chosen)),
    };
    let made = edit.run(|op| op.new_action(&state, &new))?;
    if has_transition {
        let name = chosen.0.as_deref().or(behavior.event_name(chosen.1)).unwrap_or_default();
        tracing::info!("{}", text(shown.project, "HAVOK_NewAction_Created", &[name]));
    }
    Ok(Made::Object(made))
}
