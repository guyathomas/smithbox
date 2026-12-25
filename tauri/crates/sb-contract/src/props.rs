//! The one contract behind every property grid (architecture/ui.md §8). `core-props` has the commands and the grid.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::edit::{Action, DocId};
use crate::host::Project;
use crate::{AppError, Result};

/// Gives the properties of one kind of object. Registered under the `source` of its targets.
#[allow(unused_variables)]
pub trait PropertyProvider: Send + Sync {
    /// The rows for these objects. A closed group comes without its children, only with their count. `open` has the paths
    /// of the groups the user opened; where groups start open, those he closed. `NotFound` when an object is gone.
    fn rows(&self, project: &Project, target: &Target, open: &[String]) -> Result<Vec<PropertyRow>>;

    /// The one action that makes this edit on every object of the target. It checks the edit and changes nothing. `None`
    /// when everything has that value already: then there is no step to undo, as in C#.
    fn action(&self, project: &Project, target: &Target, edit: &PropertyEdit) -> Result<Option<Box<dyn Action>>>;

    /// The documents that the rows come from. The grid asks again when one of them changes.
    fn docs(&self, project: &Project, target: &Target) -> Result<Vec<DocId>>;

    /// What the cells of each row are. The first column is the one that is edited.
    fn columns(&self, project: &Project, target: &Target) -> Result<Vec<PropertyColumn>> {
        Ok(vec![PropertyColumn::default()])
    }

    /// The options of [`Options::Named`].
    fn options(&self, project: &Project, name: &str) -> Result<Vec<Choice>> {
        Err(AppError::not_found(format!("There are no options \"{name}\"")))
    }
}

/// Adds hints, references and warnings to the rows of a provider in a lower crate, or of the same one.
pub trait Decorator: Send + Sync {
    fn decorate(&self, project: &Project, target: &Target, rows: &mut [PropertyRow]) -> Result<()>;
}

/// What a grid shows: one object, or several that are edited together.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct Target {
    /// `param/row`, `map/entity`, `hkx/object`.
    pub source: String,
    pub objects: Vec<u32>,
    /// The view of the editor it is shown in, for a provider whose rows depend on that: on a search, or on an object that is
    /// compared. An edit doesn't depend on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub view: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PropertyColumn {
    /// Empty for the only column.
    pub label: String,
    pub kind: ColumnKind,
}

/// What a column is compared with, and so its colours.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
pub enum ColumnKind {
    /// The first one. Compared with the game's own data.
    #[default]
    Edited,
    /// The game's own data.
    Vanilla,
    /// Another project. Compared with the game's own data.
    Other,
    /// An object the user chose. Compared with the edited one.
    Compared,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PropertyRow {
    /// As `sb-fields` writes it: `EntityData.EntityID`, `EntityGroupIDs[3]`.
    pub path: String,
    /// The C# name, for search, mass edit and copying.
    pub name: String,
    pub label: String,
    pub help: String,
    pub depth: u8,
    pub widget: Widget,
    /// One for each column.
    pub cells: Vec<Cell>,
    pub read_only: bool,
    /// How many rows are inside this one, whether it is open or not.
    pub children: u32,
    pub decorations: Vec<Decoration>,
}

impl PropertyRow {
    /// A row at the top with one cell; its name is also its path and label.
    pub fn new(name: impl Into<String>, widget: Widget, text: impl Into<String>) -> Self {
        let name = name.into();
        Self {
            path: name.clone(),
            label: name.clone(),
            name,
            help: String::new(),
            depth: 0,
            widget,
            cells: vec![Cell::new(text)],
            read_only: false,
            children: 0,
            decorations: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Cell {
    /// One text for each part of the value; a vector has several. None when this column has no such object or field.
    pub text: Vec<String>,
    /// The objects of the target have different values. `text` is that of the first.
    pub mixed: bool,
    /// The value isn't the one its column is compared with ([`ColumnKind`]).
    pub differs: bool,
    /// In the first column: several projects changed this value, each to another one.
    pub conflict: bool,
}

impl Cell {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: vec![text.into()], mixed: false, differs: false, conflict: false }
    }
}

/// How a value is shown and edited.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
pub enum Widget {
    Text {
        multiline: bool,
    },
    Number {
        /// What one step of a drag adds. Null for a number that can't be dragged.
        step: Option<f64>,
    },
    /// The text is `True` or `False`.
    Bool,
    Enum {
        options: Options,
    },
    /// The text is the number; each option is one bit or a mask.
    Flags {
        options: Options,
    },
    /// One label for each part, such as X, Y and Z.
    Vector {
        labels: Vec<String>,
        step: Option<f64>,
    },
    /// Red, green, blue and maybe alpha. `max` is the value of full brightness: 1 or 255.
    Color {
        alpha: bool,
        max: f64,
    },
    /// Hexadecimal.
    Bytes,
    /// A heading. With `children` it can be opened and closed; without a label it is a line between rows.
    Group,
    /// A group whose rows can be added and removed.
    List {
        resizable: bool,
        /// The kinds of entries to choose from when one is added, by the names for [`PropertyEdit::Insert`]. Empty when all
        /// entries are of one kind.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(optional, as = "Option<Vec<String>>")]
        entries: Vec<String>,
    },
    /// A component that the editor registered under this name.
    Custom {
        name: String,
        #[ts(type = "unknown")]
        data: serde_json::Value,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub enum Options {
    Inline(Vec<Choice>),
    /// For long lists that many rows share: the grid asks the provider once.
    Named(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct Choice {
    /// What the edit sends.
    pub value: String,
    pub label: String,
}

/// Something beside or under a value.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
pub enum Decoration {
    /// Under the name of the field: what its value stands for, such as `<NpcParam>`.
    Label {
        text: String,
        /// False when another field of the object says that the value isn't one of these now.
        active: bool,
    },
    Hint {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        tip: Option<String>,
    },
    Warning {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        tip: Option<String>,
    },
    /// What the value refers to.
    Reference {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        tip: Option<String>,
        /// Goes there. Null when it refers to nothing that exists.
        command: Option<String>,
        /// Goes there in a new view, where that can be done.
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        new_view: Option<String>,
    },
    /// An entry in the context menu.
    Menu {
        label: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        tip: Option<String>,
        /// Null for one that only says something. It is grey.
        command: Option<String>,
    },
    /// The value is of the kind that refers to something, also when it finds nothing. The grid writes it in their colour.
    IsReference,
    /// An entry in the context menu that runs an edit command or a task of the project, such as one that copies a name.
    Action {
        label: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        tip: Option<String>,
        command: String,
        #[ts(type = "unknown")]
        args: serde_json::Value,
    },
    /// An entry in the context menu that opens a list of values to pick from. `sb-core` answers for the link
    /// (`references/choices`).
    Pick {
        label: String,
        #[ts(type = "unknown")]
        link: serde_json::Value,
    },
    /// An entry in the context menu that reads what wasn't read yet, to find what the value refers to, and then goes there
    /// (`references/search`).
    Search {
        label: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        tip: Option<String>,
        #[ts(type = "unknown")]
        link: serde_json::Value,
        id: i32,
    },
    /// A component that the editor registered under this name.
    Custom {
        name: String,
        #[ts(type = "unknown")]
        data: serde_json::Value,
    },
}

impl Decoration {
    pub fn hint(text: impl Into<String>) -> Self {
        Self::Hint { text: text.into(), tip: None }
    }

    pub fn reference(text: impl Into<String>, command: impl Into<String>) -> Self {
        Self::Reference { text: text.into(), tip: None, command: Some(command.into()), new_view: None }
    }

    pub fn menu(label: impl Into<String>, command: impl Into<String>) -> Self {
        Self::Menu { label: label.into(), tip: None, command: Some(command.into()) }
    }
}

/// An edit in the grid. Text is parsed in Rust, by the type of the field.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum PropertyEdit {
    /// One text for each part. Null leaves a part as it is, which matters when several objects are edited.
    Set {
        path: String,
        text: Vec<Option<String>>,
    },
    /// Adds this many steps of the widget to a part of the value, counted from where the drag began.
    Step {
        path: String,
        part: u32,
        steps: f64,
    },
    Insert {
        path: String,
        index: u32,
        /// One of the `entries` of [`Widget::List`]. Without it a default one is added.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        entry: Option<String>,
    },
    Remove {
        path: String,
        index: u32,
    },
    /// Back to the value of the game's file.
    Revert {
        path: String,
    },
}

impl Widget {
    /// A list whose entries are all of one kind.
    pub fn list(resizable: bool) -> Self {
        Self::List { resizable, entries: Vec::new() }
    }
}

impl PropertyEdit {
    /// Adds an entry to a list whose entries are all of one kind.
    pub fn insert(path: impl Into<String>, index: u32) -> Self {
        Self::Insert { path: path.into(), index, entry: None }
    }

    pub fn path(&self) -> &str {
        match self {
            Self::Set { path, .. }
            | Self::Step { path, .. }
            | Self::Insert { path, .. }
            | Self::Remove { path, .. }
            | Self::Revert { path } => path,
        }
    }
}
