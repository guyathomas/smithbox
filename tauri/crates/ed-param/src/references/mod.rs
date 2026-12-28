//! What params refer to and what refers to them. Package `param-references`.
//!
//! [`References`] adds to the grid what each field of a row leads to; the values of other editors that lead to rows and the
//! project enums are answered by the services that [`resolver`] registers. [`used_by`] goes the other way.
//!
//! The commands are `param/references/<verb>`.

mod color;
mod decorate;
mod distribution;
mod field_offset;
mod files;
mod graph;
mod icons;
mod names;
mod resolve;
mod resolver;
mod search;
mod texts;
mod used_by;

use std::sync::Arc;

use sb_contract::services::UsedBy;
use sb_contract::Registry;
use sb_core::reference_helpers::{ProjectEnums, Resolver};

pub use decorate::References;
pub use graph::{calc_correct, export as export_graph, soul_cost, Curve, ParamGraph};
pub use icons::{icon_prefixes, icon_prefixes_of};
pub(crate) use names::names_for_rows;
pub use names::{give_names, take_names, NameSource};
pub use resolve::{as_id, holds, FoundRow, Rows};
pub use texts::RowTexts;

use crate::ui_fields::ROW;

pub fn register(r: &mut Registry) {
    r.decorator(ROW, Arc::new(References));
    r.service::<dyn Resolver>(Arc::new(resolver::ParamRows));
    r.service::<dyn ProjectEnums>(Arc::new(resolver::ParamEnums));
    r.service::<dyn UsedBy>(Arc::new(resolver::ParamUses));
    r.query("param/references/graph", graph::graph);
    r.query("param/references/distribution", distribution::distribution);
    r.query("param/references/text-of-row", texts::link_of_row);
    r.edit("param/references/search", search::search);
    r.edit("param/references/set-color", color::set);
    r.edit("param/references/copy-name", names::copy);
    r.edit("param/references/inherit-name", names::inherit);
    r.edit("param/references/name-from-text", texts::name_from_text);
    r.edit("param/references/text-from-name", texts::text_from_name);
    r.edit("param/references/take-names", names::take);
    r.task("param/references/reveal", |cx, args: files::FileOfField| files::reveal(&cx, args));
    r.task("param/references/export-graph", |cx, args: graph::Of| graph::export(&cx, args));
    r.task("param/references/uses", |cx, args: used_by::Of| used_by::all_uses(&cx, args));
}
