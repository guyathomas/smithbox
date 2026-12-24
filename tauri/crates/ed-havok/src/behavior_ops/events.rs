use sb_contract::Result;

use super::edit::{is_blank, Operation};

impl Operation<'_> {
    /// Adds an event: its name and its `hkbEventInfo`, which has no flags in any file of the games. Gives its number.
    pub fn add_event(&mut self, name: &str) -> Result<i32> {
        if is_blank(name) {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_No_Name", &[]));
        }
        let names = self.list(&self.behavior.symbols.string_data, "eventNames");
        let data = self.behavior.symbols.graph_data.as_ref();
        let infos = data.and_then(|data| self.list(data, "eventInfos"));
        let (Some(names), Some(infos)) = (names, infos) else {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_No_Graph_Data", &[]));
        };
        if self.behavior.find_event(name).is_some() {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_Event_Exists", &[&name]));
        }
        let Some(info) = self.entry_for(&infos) else {
            return Err(self.refuse("HAVOK_BehaviorActions_Error_Cannot_Create", &[&"hkbEventInfo"]));
        };
        let index = self.draft.push(&names, name)?;
        self.draft.push(&infos, info)?;
        Ok(index as i32)
    }

    /// The number of an event for a transition: that of the new one with this name, or one that is there.
    pub(super) fn event(&mut self, event: Event) -> Result<i32> {
        match event {
            Event::New(name) => self.add_event(name),
            Event::Known(index) if self.behavior.event_name(index).is_some() => Ok(index),
            Event::Known(_) => Err(self.refuse("HAVOK_BehaviorActions_Error_No_Event", &[])),
        }
    }
}

/// The event that a new transition is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event<'a> {
    /// One to add, with this name.
    New(&'a str),
    Known(i32),
}
