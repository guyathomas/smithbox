//! The time acts of the project and of the game: finding, reading, comparing, saving. Package `script-tae-data`.
//!
//! A *source* is a binder with time acts: the anibnd of a character, the binder of an object or asset, or a behbnd of
//! Armored Core VI. [`TimeActBanks`] is a part of the project that lists them. A source is read when a view opens it, with
//! [`open_source`], and is then a document. Reading it needs only a shared lock. Whoever changes a time act does so in an
//! action, with [`TimeActBanks::edit_event`] and its neighbours, and names the source's document in the `Changes`.
//!
//! Sources, time acts, animations, events and event groups have ids of the project
//! (tauri/docs/architecture/backend.md §4.6), called `uid` here because all but the groups have an ID in the game too.
//!
//! Not here, although `TimeActContainerWrapper` has it: the models in the binder at [`TimeActSource::model`] (its
//! `PopulateModelList` and `GetPrimaryModel`). They belong to the playback, package `script-tae-playback`.

mod animation_files;
mod assets;
mod behavior;
mod binders;
mod compare;
mod copied;
mod duplicate;
mod links;
mod loading;
mod model;
mod objects;
mod reading;
mod rules;
mod save_check;
mod saving;
mod sources;
mod template;
mod vanilla;

use std::sync::Arc;

use sb_contract::Registry;
use sb_project::vfs::Text;
use sb_settings::localization::Argument;
use sb_settings::Localization;

pub use animation_files::{character_binders, AnimationFiles, AnimationFilesOf, StoredAnimation};
pub use assets::{
    FieldAnnotation, FieldMeta, GroupLookup, GroupMapEntry, Simulation, SimulationRole, TimeActAssets, TimeActDef,
};
pub use behavior::{registration, why_not_register};
pub use binders::BinderFormat;
pub use compare::{
    animations_equal, ends_equal, event_lists_equal, events_equal, groups_equal, headers_equal, match_events,
    mini_headers_equal, parameters_equal, ComparedAnimation, ComparedEvent, EventMatch, EventPair,
};
pub use copied::{replace_ignoring_case, CopiedAnimation};
pub use duplicate::{prepare_files, DuplicatedFiles, MovedFiles};
pub use links::{identical_events, importers, ImportLink};
pub use loading::{add_character_source, load, open_source, read_copy, release_source, unload, TimeActEditor};
pub(crate) use loading::{register_character_source, EDITOR};
pub use model::{Animation, Event, EventGroup, Ids, Import, TimeAct, TimeActEntry, TimeActFile};
pub use objects::{AnimationEdit, TimeActEdit};
pub use reading::{read_time_acts, ParsedTimeAct, Reading};
pub use rules::{SourceKind, SourceRules};
pub use save_check::{check_before_save, SaveFix, SaveIssue};
pub use saving::{pending_files, save_issues};
pub(crate) use sources::ReviewedClip;
pub use sources::{with_ids, OpenSource, PendingAnimationFile, Place, Scan, TimeActBanks, TimeActSource};
pub use template::{forced_bytes, preview_forced, why_no_layout, ByteChange};
pub use vanilla::{AnimationDiff, EntryDiff, VanillaEntry, VanillaSource, VanillaTimeAct};

/// The editor, and the search for sources, which runs by itself when the project is loaded. The commands for lists and
/// edits are in their packages.
pub fn register(r: &mut Registry) {
    r.editor(Arc::new(TimeActEditor));
    r.task("tae/scan", |cx, (): ()| loading::scan(&cx));
}

/// The texts in the user's language, also for what runs outside of a lock.
pub fn text_of(localization: Arc<Localization>) -> Text {
    Arc::new(move |key, arguments| {
        let arguments: Vec<_> = arguments.iter().map(|argument| argument as &dyn Argument).collect();
        localization.format(key, &arguments)
    })
}
