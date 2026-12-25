use std::sync::Arc;

use ed_param::ui_fields::ROW;
use sb_contract::Registry;
use serde::Deserialize;
use ts_rs::TS;

use super::buttons::MapButtons;
use super::slots::{add_other_half, change, is_taken, slots_of, SlotChange};
use super::{patterns, placement, treasures};

pub fn register(r: &mut Registry) {
    r.decorator(ROW, Arc::new(MapButtons));
    // Null when no treasure gives the item lot
    r.task("map/treasure/find", |cx, args: LotRow| treasures::find(&cx, args.row));

    // Null for a param without slots
    r.query("map/random-appear", |project, args: ShownIn| slots_of(project, args.view));
    r.query("map/random-appear/is-taken", |project, args: FreeId| is_taken(project, args.row, args.id));
    r.edit("map/random-appear/change", |project, args: ChangeSlots| change(project, args.row, args.change));
    r.edit("map/random-appear/add-other-half", |project, args: AddOtherHalf| {
        add_other_half(project, args.view, args.row, args.id)
    });

    // Null for a param that puts nothing into the maps
    r.query("map/placement", |project, args: ShownIn| placement::placement_of(project, args.view));

    // Null without the params
    r.query("map/patterns", |project, (): ()| patterns::patterns(project));
    r.query("map/pattern", |project, args: OfPattern| patterns::pattern(project, args.pattern));
    r.edit("map/pattern/clone", |project, args: ClonePattern| patterns::clone(project, args.pattern, args.target));
}

/// A row of an item lot param, by its unique id.
#[derive(Debug, Deserialize, TS)]
struct LotRow {
    row: u32,
}

/// The view of the Param Editor whose active row is asked for.
#[derive(Debug, Deserialize, TS)]
struct ShownIn {
    view: u32,
}

/// An ID for a new row in the param of `row`.
#[derive(Debug, Deserialize, TS)]
struct FreeId {
    row: u32,
    id: i32,
}

#[derive(Debug, Deserialize, TS)]
struct ChangeSlots {
    row: u32,
    change: SlotChange,
}

#[derive(Debug, Deserialize, TS)]
struct AddOtherHalf {
    /// Selects the new row.
    view: u32,
    row: u32,
    id: i32,
}

#[derive(Debug, Deserialize, TS)]
struct OfPattern {
    pattern: i32,
}

#[derive(Debug, Deserialize, TS)]
struct ClonePattern {
    pattern: i32,
    target: i32,
}
