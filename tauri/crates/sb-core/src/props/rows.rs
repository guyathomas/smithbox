use std::collections::HashSet;

use sb_contract::props::Options;
use sb_contract::{Cell, ColumnKind, PropertyRow, Widget};
use sb_fields::{Attribute, FieldDesc, FieldPath, FieldType, Items, Node, Object, Step, Value};
use sb_settings::settings::Localization;

use super::change::can_set;
use super::text::{self, part_type};

/// A longer list is split into parts that open one by one, as the C# program has pages for it.
const PART: usize = 100;

/// Longer ones are only counted: the page would have to show them in one line.
const MOST_BYTES: usize = 4096;

/// What [`rows_of`] shows beside the object itself.
pub struct RowOptions<'a> {
    pub words: &'a Localization,
    /// As the provider got it.
    pub open: &'a [String],
    /// Groups and lists start open, but for lists of more than 100 and those with `[MsbCollapsedList]`, as in the Map and
    /// Havok Editor.
    pub starts_open: bool,
    pub read_only: bool,
    /// The objects that are edited together with this one.
    pub others: &'a [&'a dyn Object],
    /// The same object in the game's own data, whether it has a column or not.
    pub vanilla: Option<&'a dyn Object>,
    /// The columns after the first one.
    pub columns: &'a [(ColumnKind, Option<&'a dyn Object>)],
    /// Which fields to leave out, with all that is in them.
    pub hidden: Option<&'a IsHidden<'a>>,
    /// Puts labels, help and more into the row of a field or entry.
    pub each: Option<&'a DressRow<'a>>,
}

/// Whether a field of an object isn't shown.
pub type IsHidden<'a> = dyn Fn(&dyn Object, &FieldDesc) -> bool + 'a;
/// Adds to a row.
pub type DressRow<'a> = dyn Fn(&FieldOfRow, &mut PropertyRow) + 'a;

/// What a row is of.
pub struct FieldOfRow<'a> {
    pub owner: &'a dyn Object,
    pub field: &'a FieldDesc,
    /// Of the value itself: for an entry that of the element.
    pub ty: &'a FieldType,
    /// Where an entry is in its list.
    pub index: Option<usize>,
    /// `None` for groups and lists.
    pub value: Option<&'a Value>,
}

impl<'a> RowOptions<'a> {
    pub fn new(words: &'a Localization, open: &'a [String]) -> Self {
        Self {
            words,
            open,
            starts_open: false,
            read_only: false,
            others: &[],
            vanilla: None,
            columns: &[],
            hidden: None,
            each: None,
        }
    }
}

/// The values of one row, for a provider that has them itself: `Cells { edited: &[value], .. }.make()`.
#[derive(Debug, Clone, Copy)]
pub struct Cells<'a> {
    /// Of each object that is edited, at least one. `None` where the object has no such field.
    pub edited: &'a [Option<Value>],
    /// `None` when there is nothing to compare with.
    pub vanilla: Option<&'a Value>,
    pub columns: &'a [(ColumnKind, Option<Value>)],
}

impl Cells<'_> {
    /// Compares and prints them by the rules of `ParamFieldWindow.cs`.
    pub fn make(&self) -> Vec<Cell> {
        let first = self.edited.first().and_then(Option::as_ref);
        let differ = |a: Option<&Value>, b: Option<&Value>| a.zip(b).is_some_and(|(a, b)| a != b);
        let is_modified = differ(first, self.vanilla);
        let others = self.columns.iter().filter(|(kind, value)| {
            *kind == ColumnKind::Other && differ(value.as_ref(), first) && differ(value.as_ref(), self.vanilla)
        });
        let changes = others.count() + usize::from(is_modified);
        let edited = Cell {
            text: first.map(text::parts).unwrap_or_default(),
            mixed: self.edited.iter().skip(1).any(|value| value.as_ref() != first),
            differs: is_modified,
            conflict: changes > 1,
        };
        let column = |(kind, value): &(ColumnKind, Option<Value>)| {
            let value = value.as_ref();
            let against = if *kind == ColumnKind::Compared { first } else { self.vanilla };
            let text = value.map(text::parts).unwrap_or_default();
            Cell { text, differs: differ(value, against), ..Cell::default() }
        };
        std::iter::once(edited).chain(self.columns.iter().map(column)).collect()
    }
}

/// The rows for every field that C# shows, in its order and with its names as labels. Providers then put in the labels,
/// help and options they have.
pub fn rows_of(object: &dyn Object, options: &RowOptions) -> Vec<PropertyRow> {
    let toggled = options.open.iter().map(String::as_str).collect();
    let mut rows = Rows { object, options, toggled, path: Vec::new(), depth: 0, rows: Vec::new() };
    rows.object(object, options.starts_open);
    rows.rows
}

/// How a plain value of this type is edited. `None` for groups and lists.
pub fn widget_of(ty: &FieldType, attributes: &[Attribute]) -> Option<Widget> {
    let step = text::step_size(ty);
    let vector = |labels: &[&str]| Widget::Vector { labels: labels.iter().map(|&label| label.into()).collect(), step };
    Some(match ty.required() {
        FieldType::Bool => Widget::Bool,
        FieldType::String => Widget::Text { multiline: false },
        FieldType::Vector2 => vector(&["X", "Y"]),
        FieldType::Vector3 => vector(&["X", "Y", "Z"]),
        FieldType::Vector4 | FieldType::Quaternion => vector(&["X", "Y", "Z", "W"]),
        FieldType::Color => {
            let supports = attributes.iter().find(|a| a.name == "SupportsAlpha").and_then(|a| a.arg("Supports"));
            Widget::Color { alpha: !supports.is_some_and(|value| value.eq_ignore_ascii_case("false")), max: 255.0 }
        }
        FieldType::Enum(ty) => {
            let choice = |option: &sb_fields::EnumOption| sb_contract::props::Choice {
                value: option.name.to_string(),
                label: format!("{}: {}", option.value, option.name),
            };
            Widget::Enum { options: Options::Inline(ty.options.iter().map(choice).collect()) }
        }
        FieldType::Array(element, _) | FieldType::List(element) if **element == FieldType::U8 => Widget::Bytes,
        FieldType::Array(..) | FieldType::List(_) | FieldType::Object(_) | FieldType::AnyOf(..) => return None,
        _ => Widget::Number { step },
    })
}

struct Rows<'a> {
    object: &'a dyn Object,
    options: &'a RowOptions<'a>,
    toggled: HashSet<&'a str>,
    path: Vec<Step>,
    depth: u8,
    rows: Vec<PropertyRow>,
}

/// One field or item.
struct Entry<'a> {
    name: String,
    owner: &'a dyn Object,
    field: &'a FieldDesc,
    ty: &'a FieldType,
    index: Option<usize>,
}

impl Entry<'_> {
    fn can_set(&self) -> bool {
        self.index.is_some() || can_set(self.field)
    }
}

impl Rows<'_> {
    fn object(&mut self, object: &dyn Object, starts_open: bool) {
        let ty = object.object_type();
        for (index, field) in ty.visible() {
            if self.options.hidden.is_some_and(|hidden| hidden(object, field)) {
                continue;
            }
            let entry = Entry { name: field.name.to_string(), owner: object, field, ty: &field.ty, index: None };
            self.path.push(Step::Field(entry.name.clone()));
            self.node(object.node_at(index), || object.get_at(index), entry, starts_open);
            self.path.pop();
        }
    }

    fn node(&mut self, node: Node, value: impl FnOnce() -> Option<Value>, entry: Entry, starts_open: bool) {
        if let Some(widget) = widget_of(entry.ty, &entry.field.attributes) {
            return self.value(value().unwrap_or_default(), widget, &entry);
        }
        match node {
            Node::Object(object) => self.group(object, entry, starts_open),
            Node::Items(items) => self.list(items, entry, starts_open),
            Node::Leaf => match value().unwrap_or_default() {
                Value::Object(object) => self.group(&*object, entry, starts_open),
                Value::Array(items) => self.list(&items, entry, starts_open),
                // Nothing is there
                _ => {
                    let row = self.row(Widget::Group, &entry);
                    self.push(row, &entry, None);
                }
            },
        }
    }

    fn value(&mut self, value: Value, mut widget: Widget, entry: &Entry) {
        let path = FieldPath::from(self.path.clone());
        let get = |object: &dyn Object| path.get(object).ok();
        let column = |(kind, object): &(ColumnKind, Option<&dyn Object>)| (*kind, object.and_then(get));
        let columns: Vec<_> = self.options.columns.iter().map(column).collect();
        let others = self.options.others.iter().map(|&object| get(object));
        let edited: Vec<_> = std::iter::once(Some(value)).chain(others).collect();
        let vanilla = self.options.vanilla.and_then(get);
        let is_long = |value: &Value| matches!(value, Value::Bytes(bytes) if bytes.len() > MOST_BYTES);

        if let Widget::Text { multiline } = &mut widget {
            *multiline = edited.iter().flatten().any(|value| value.as_str().is_some_and(|text| text.contains('\n')));
        }
        let without_alpha = matches!(widget, Widget::Color { alpha: false, .. });
        let mut row = self.row(widget, entry);
        row.read_only |= edited.iter().flatten().any(is_long);
        row.cells = Cells { edited: &edited, vanilla: vanilla.as_ref(), columns: &columns }.make();
        let values = std::iter::once(&edited[0]).chain(columns.iter().map(|(_, value)| value));
        for (cell, value) in row.cells.iter_mut().zip(values) {
            match value {
                Some(value) if is_long(value) => {
                    cell.text = vec![self.options.words.format("PROPS_Bytes", &[&value.len().unwrap_or_default()])];
                }
                Some(Value::Color(_)) if without_alpha => cell.text.truncate(3),
                // No vector: an empty text for each part
                Some(Value::Null) => {
                    let count = part_type(entry.ty.required()).map_or(1, |(_, count)| count);
                    cell.text = vec![String::new(); count];
                }
                _ => {}
            }
        }
        self.push(row, entry, edited[0].as_ref());
    }

    fn push(&mut self, mut row: PropertyRow, entry: &Entry, value: Option<&Value>) {
        if let Some(each) = self.options.each {
            let Entry { owner, field, ty, index, .. } = *entry;
            each(&FieldOfRow { owner, field, ty, index, value }, &mut row);
        }
        self.rows.push(row);
    }

    fn group(&mut self, object: &dyn Object, entry: Entry, starts_open: bool) {
        let ty = object.object_type();
        let mut row = self.row(Widget::Group, &entry);
        row.children = ty.visible().count() as u32;
        // Which kind of object it is. The full name is `SoulsFormats.MSBE+Part+Enemy`
        self.compare_group(&mut row, text::short_name(&ty.name), false);
        let is_open = self.is_open(&row.path, starts_open);
        self.push(row, &entry, None);
        if is_open {
            self.depth = self.depth.saturating_add(1);
            self.object(object, starts_open);
            self.depth -= 1;
        }
    }

    fn list(&mut self, items: &dyn Items, entry: Entry, starts_open: bool) {
        let count = items.len();
        let resizable = matches!(entry.ty.required(), FieldType::List(_)) && !self.options.read_only;
        let entries = match entry.ty.element().map(FieldType::required) {
            Some(FieldType::AnyOf(_, types)) => types.iter().map(|ty| text::short_name(&ty.name).to_owned()).collect(),
            _ => Vec::new(),
        };
        let mut row = self.row(Widget::List { resizable, entries }, &entry);
        row.children = count as u32;
        let is_long = count > PART;
        self.compare_group(&mut row, &count.to_string(), is_long);
        let path = row.path.clone();
        let is_closed = is_long || entry.field.attributes.iter().any(|attribute| attribute.name == "MsbCollapsedList");
        let is_open = self.is_open(&path, starts_open && !is_closed);
        self.push(row, &entry, None);
        let Some(element) = entry.ty.element().filter(|_| is_open) else { return };

        let item = |rows: &mut Self, index: usize| {
            let name = format!("{}[{index}]", entry.name);
            let entry = Entry { name, owner: entry.owner, field: entry.field, ty: element, index: Some(index) };
            rows.path.push(Step::Index(index));
            rows.node(items.node_item(index), || items.get_item(index), entry, starts_open && !is_long);
            rows.path.pop();
        };
        self.depth = self.depth.saturating_add(1);
        if is_long {
            for first in (0..count).step_by(PART) {
                let last = (first + PART).min(count) - 1;
                let mut row = PropertyRow::new(format!("{first} - {last}"), Widget::Group, "");
                // Not a path to anything, only for `open`
                row.path = format!("{path}[{first}-{last}]");
                row.depth = self.depth;
                row.read_only = true;
                row.children = (last - first + 1) as u32;
                row.cells = vec![Cell::default(); 1 + self.options.columns.len()];
                let is_open = self.is_open(&row.path, false);
                self.rows.push(row);
                if is_open {
                    self.depth = self.depth.saturating_add(1);
                    (first..=last).for_each(|index| item(self, index));
                    self.depth -= 1;
                }
            }
        } else {
            (0..count).for_each(|index| item(self, index));
        }
        self.depth -= 1;
    }

    /// Fills the cells of a group or list. Comparing means to copy it, so that is done only when there is something to
    /// compare it with. A long list, such as the vertices of a mesh, counts as mixed only when the others have not as many
    /// entries: all of them would be copied for each object on every edit.
    fn compare_group(&self, row: &mut PropertyRow, text: &str, is_long: bool) {
        row.cells = vec![Cell::default(); 1 + self.options.columns.len()];
        row.cells[0].text = vec![text.to_owned()];
        if self.options.vanilla.is_none() && self.options.others.is_empty() {
            return;
        }
        let path = FieldPath::from(self.path.clone());
        if is_long && self.options.vanilla.is_none() {
            let count = |other: &&dyn Object| match path.node(*other) {
                Some(Node::Items(items)) => Some(items.len() as u32),
                _ => None,
            };
            row.cells[0].mixed = self.options.others.iter().any(|other| count(other) != Some(row.children));
            return;
        }
        let Ok(value) = path.get(self.object) else { return };
        row.cells[0].differs =
            self.options.vanilla.and_then(|vanilla| path.get(vanilla).ok()).is_some_and(|other| other != value);
        row.cells[0].mixed = self.options.others.iter().any(|&other| path.get(other).ok().as_ref() != Some(&value));
    }

    fn row(&self, widget: Widget, entry: &Entry) -> PropertyRow {
        PropertyRow {
            path: FieldPath::from(self.path.clone()).to_string(),
            depth: self.depth,
            read_only: self.options.read_only || !entry.can_set(),
            cells: vec![Cell::default(); 1 + self.options.columns.len()],
            ..PropertyRow::new(entry.name.clone(), widget, "")
        }
    }

    fn is_open(&self, path: &str, starts_open: bool) -> bool {
        self.toggled.contains(path) != starts_open
    }
}
