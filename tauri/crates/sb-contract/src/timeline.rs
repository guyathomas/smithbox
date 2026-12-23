//! What an editor and the timeline of the page say to each other: `ui/src/lib/timeline`, architecture/timeline.md. Times are
//! frames, which may have a fraction. Each editor has its own commands with these types.
//!
//! The kinds are written small, as the page has them. In TypeScript the names begin with `Timeline`.

use serde::{Deserialize, Serialize, Serializer};
use ts_rs::TS;

/// From one time to a later one.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[ts(rename = "TimelineSpan")]
pub struct Span {
    pub start: f64,
    pub end: f64,
}

impl Span {
    /// Whether [`Picked::Box`] takes a bar. `None`: it has no end. One that ends before it begins counts as if it ended there.
    pub fn takes_bar(&self, start: f64, end: Option<f64>) -> bool {
        start < self.end && end.is_none_or(|end| end.max(start) > self.start)
    }

    /// Whether [`Picked::Box`] takes a mark.
    pub fn takes_mark(&self, at: f64) -> bool {
        self.start <= at && at <= self.end
    }
}

/// The same item has the same one again after an undo. No bar has the id of a mark. A mark that stands for several keys has an
/// id of its own. An item keeps its id while a live edit moves it; without live edits it may be made of the row and the frame.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(untagged)]
#[ts(rename = "TimelineId")]
pub enum ItemId {
    Number(u32),
    Text(String),
}

impl From<u32> for ItemId {
    fn from(id: u32) -> Self {
        Self::Number(id)
    }
}

impl From<String> for ItemId {
    fn from(id: String) -> Self {
        Self::Text(id)
    }
}

/// What the user wants to have selected.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[ts(rename = "TimelinePicked")]
pub enum Picked {
    Only {
        id: ItemId,
    },
    Toggle {
        id: ItemId,
    },
    Add {
        id: ItemId,
    },
    None,
    /// What [`Span::takes_bar`] and [`Span::takes_mark`] say, in these rows, both included, but no bar that is `locked`. No
    /// ids, because the page may not have all of them.
    Box {
        rows: (u32, u32),
        span: Span,
        add: bool,
    },
}

/// What a drag or an arrow key asks for, on everything that is selected. A distance in frames and no new times, as Rust does the
/// arithmetic. It is a whole number unless the user asked for exact times.
///
/// `id` is the item that was taken hold of. Change nothing when that item is there and isn't selected: the press on it may have
/// been refused, and then something else would be moved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[ts(rename = "TimelineDrag")]
pub enum Drag {
    /// This and the next two leave bars alone whose [`Edit`] doesn't allow it.
    Move { id: ItemId, by: f64, copy: bool },
    /// The start of each bar by itself: a frame of it is left at least, and one that was shorter doesn't get longer.
    Start { id: ItemId, by: f64 },
    /// The same for the end. A bar without one keeps none.
    End { id: ItemId, by: f64 },
    /// Of marks: each becomes `pivot + (at - pivot) * factor`, rounded half to even and kept inside of what is shown.
    Scale { id: ItemId, pivot: f64, factor: f64, copy: bool },
}

impl Drag {
    pub fn id(&self) -> &ItemId {
        match self {
            Self::Move { id, .. } | Self::Start { id, .. } | Self::End { id, .. } | Self::Scale { id, .. } => id,
        }
    }
}

/// What the page needs: what is seen and half as much on each side.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "TimelineWindow")]
pub struct Window {
    pub first_row: u32,
    /// Not included.
    pub last_row: u32,
    pub from: f64,
    pub to: f64,
    /// Frames in a pixel. Marks that are closer than that can be joined to one.
    pub per_pixel: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "TimelineRow")]
pub struct Row {
    /// Unique in the timeline, and the same for the same row when the rows are made anew.
    pub id: String,
    pub label: String,
    /// How far it is indented, in steps.
    pub depth: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tone: Option<Tone>,
    /// `None`: there is nothing to fold.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub open: Option<bool>,
    pub empty: Empty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(rename = "TimelineTone")]
pub enum Tone {
    Dull,
    Active,
}

/// What a press beside the bars and marks of a row does.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(rename = "TimelineEmpty")]
pub enum Empty {
    /// Draws a box.
    #[default]
    Box,
    /// Moves the playhead.
    Scrub,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "TimelineBar")]
pub struct Bar {
    pub id: ItemId,
    pub row: u32,
    pub start: f64,
    /// `None`: to the end of the timeline. That end can't be dragged.
    pub end: Option<f64>,
    pub label: String,
    /// For CSS, also `var(--name)`.
    pub color: String,
    pub selected: bool,
    /// The one of several selected whose values the properties show.
    pub primary: bool,
    pub edit: Edit,
    /// Can't be selected either: a press does what it does beside the bars.
    pub locked: bool,
    /// Paler, such as what a filter leaves out.
    pub dull: bool,
    /// Won't have any effect.
    pub hatched: bool,
    /// The colour of a triangle in the corner.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub corner: Option<String>,
    /// A colour.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub outline: Option<String>,
    /// Times of small diamonds on the bar, which are only there to be seen.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<f64>>", optional)]
    pub points: Vec<f64>,
}

impl Bar {
    /// One that can be selected and not dragged.
    pub fn new(id: impl Into<ItemId>, row: u32, start: f64, end: Option<f64>, color: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            row,
            start,
            end,
            label: String::new(),
            color: color.into(),
            selected: false,
            primary: false,
            edit: Edit::default(),
            locked: false,
            dull: false,
            hatched: false,
            corner: None,
            outline: None,
            points: Vec::new(),
        }
    }
}

/// What of a bar can be dragged.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "TimelineEdit")]
pub struct Edit {
    pub r#move: bool,
    pub start: bool,
    pub end: bool,
}

impl Edit {
    pub const ALL: Self = Self { r#move: true, start: true, end: true };
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(rename = "TimelineMark")]
pub struct Mark {
    pub id: ItemId,
    pub row: u32,
    pub at: f64,
    pub color: String,
    pub shape: Shape,
    /// From its middle to its edge, in rem.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub size: Option<f32>,
    #[ts(type = "boolean | \"some\"")]
    pub selected: Selected,
}

impl Mark {
    pub fn new(id: impl Into<ItemId>, row: u32, at: f64, color: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            row,
            at,
            color: color.into(),
            shape: Shape::default(),
            size: None,
            selected: Selected::No,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(rename = "TimelineShape")]
pub enum Shape {
    #[default]
    Diamond,
    Square,
}

/// Of a mark. In JSON `false`, `"some"` and `true`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Selected {
    #[default]
    No,
    /// It stands for several keys, and not all of them are selected.
    Some,
    Yes,
}

impl From<bool> for Selected {
    fn from(selected: bool) -> Self {
        if selected {
            Self::Yes
        } else {
            Self::No
        }
    }
}

impl Serialize for Selected {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Some => serializer.serialize_str("some"),
            _ => serializer.serialize_bool(*self == Self::Yes),
        }
    }
}
