//! The search over the entries of maps, and the mass edit of what it finds.
//!
//! A [`Query`] or [`MassEditFilter`] gives a [`QueryFilter`], and [`search`] runs it over [`Source`]s: files, or the
//! maps that the Map Editor has open and lends through [`EditorMaps`]. For a mass edit, [`plan()`] works out what
//! [`EditStep`]s make of the matches, and [`apply_edit`] carries it out: it writes the maps that aren't open, and hands
//! back the edits of those that are, for the Map Editor to run as one action.

mod apply;
mod compare;
mod entry;
mod fields;
mod filter;
mod kept;
mod number;
mod plan;
mod random;
mod references;
mod run;
mod source;
mod step;
mod value;

pub use apply::{apply_delete, apply_edit, unopened_maps, Applied, FieldChange, OpenDeletion, OpenEdit};
pub use compare::{Comparison, TextTest, ValueTest};
pub use entry::{Category, Entry, EntryKey, OpenEntry, Resolved, Resolver};
pub use fields::{field_at, fields, EntryFields, FieldInfo, FieldNames, FieldRef, FieldVisitor, QueryField};
pub use filter::{Condition, MassEditFilter, Query, QueryCategory, QueryFilter, QueryLevel};
pub use kept::KeptFields;
pub use number::{parse_number, parse_numbers};
pub use plan::{matched_fields, plan, MatchedField, Plan, PlannedChange, PlannedSkip};
pub use random::{Random, RandomSource};
pub use run::{search, MapAccess, MapFailure, Monitor, QueryMatch, SearchSummary};
pub use source::{all_sources, open_sources, EditorMaps, OpenState, Source, SourceData};
pub use step::{EditStep, Operator, SkipReason};
pub use value::{enum_name, short_text, shown_value, type_name, value_text, FieldKind};
