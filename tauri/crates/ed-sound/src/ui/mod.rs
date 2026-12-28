//! The views with their lists of banks, sounds and events, and what is known about the selected ones. Package `script-sound-ui`
//! (tauri/docs/packages/script-sound-ui.md).
//!
//! [`SoundViews`] is a part of the project, there as long as the editor is loaded. Each view has its own history,
//! `HistoryId { editor: "sound", view }`, as in C#.

mod lists;
mod panels;
mod properties;
mod views;

use std::sync::Arc;

use sb_contract::{HistoryId, Registry};

pub use lists::actions;
pub use panels::{BankStateName, OpenSoundViews, SoundBankInfo, SoundPanel, SoundSearches};
pub use properties::format_text;
pub use properties::{SoundAlias, SoundFact, SoundLink, SoundProperties};
pub use views::{FindSounds, Search, Searched, SoundTab, SoundView, SoundViews};

const EDITOR: &str = "sound";

pub fn register(r: &mut Registry) {
    views::register(r);
    panels::register(r);
    properties::register(r);
    r.list("sound/banks", Arc::new(lists::BankList));
    r.list("sound/sounds", Arc::new(lists::SoundList));
    r.list("sound/events", Arc::new(lists::EventList));
}

/// Every view has a history of its own.
fn history(view: u32) -> HistoryId {
    HistoryId { editor: EDITOR, view }
}
