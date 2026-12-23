//! Event scripts (EMEVD). Package `script-emevd-core` (tauri/docs/packages/script-emevd-core.md).

mod checks;
mod compare;
mod control_flow;
mod event_ops;
mod inline;
mod mass_edit;
mod script;
mod structure;
mod structure_edit;
mod value_roles;

use sb_contract::Registry;

pub use checks::{check, check_own_flags, flag_target, map_parts, own_flag, FlagTarget, Problem, ProblemKind};
pub use compare::{same_body, same_event, same_properties};
pub use control_flow::{has_flow, Flow};
pub use event_ops::{call_lines, copy_event, next_free_id, search, Hit, Query};
pub use inline::{inline, CallArg, Inlined, InlinedArg};
pub use mass_edit::{plan, MassChange, MassQuery, PlannedChange};
pub use script::{
    arg_name, assign_lanes, id_of, int_of, key_of, range_of, slots, BlockKind, Layouts, Line, Script, Slot, Span,
};
pub use structure::{
    compile, decompile, flat_rows, lines_of, rows, structured_lines, Compiled, Node, NodeKind, Part, Row, RowKind, Rows,
};
pub use structure_edit::{
    copy, find, finish_checked, place_of, unit_leads, unit_of, ClipLine, ClipParam, EditResult, ListOf, Origin, Patch,
    Place, Refusal, TreeEdit, Unit,
};
pub use value_roles::{is_passed, slot_uses, uses, FindTarget, RoleStep, RoleUse};

pub fn register(_: &mut Registry) {}
