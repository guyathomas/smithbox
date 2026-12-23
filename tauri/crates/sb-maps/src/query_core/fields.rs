use std::collections::HashMap;
use std::ops::ControlFlow;
use std::sync::Arc;

use sb_fields::{Access, FieldDesc, FieldType, Items, Node, Object, TypeDesc, TypeRef, Value};
use sb_msb::MsbEntry;

use super::compare::TextTest;
use super::value::{enum_name, shown_value, value_text};
use crate::meta::{FieldMeta, MapMeta};

/// Fields are listed no deeper than this, in case a type has one of its own.
const MAX_DEPTH: usize = 8;

/// What a search knows about fields: [`MapMeta`], or `()` for nothing.
pub trait FieldNames: Send + Sync {
    /// `owner` is the C# name of the class that has the field, such as `SoulsFormats.MSBE+Part+Enemy`.
    fn field(&self, owner: &str, field: &str) -> Option<&FieldMeta>;
}

impl FieldNames for MapMeta {
    fn field(&self, owner: &str, field: &str) -> Option<&FieldMeta> {
        self.field(owner, field)
    }
}

impl FieldNames for () {
    fn field(&self, _owner: &str, _field: &str) -> Option<&FieldMeta> {
        None
    }
}

/// Which field of an entry it is. All entries of the same type share it.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldInfo {
    /// How it is found from the entry, as the text of an [`sb_fields::FieldPath`]: `Unk1.CharaInitID`,
    /// `EntityGroupIDs[3]`.
    pub path: String,
    /// The last part of the path.
    pub name: String,
    /// The name that is known for it, or else its own.
    pub display_name: String,
    /// The class that has the field, such as `SoulsFormats.MSBE+Part+Enemy`.
    pub owner: String,
    /// The field of that class.
    pub property: String,
    /// The position in the field's array or list.
    pub index: Option<usize>,
    /// The type of the value: that of an item for an array or list.
    pub ty: FieldType,
}

/// A field with its value as it was when it was found (`MsbQueryField`).
#[derive(Debug, Clone, PartialEq)]
pub struct QueryField {
    pub info: Arc<FieldInfo>,
    pub value: Value,
}

impl QueryField {
    /// The value as text, with the number of an enum.
    pub fn text(&self) -> String {
        value_text(&self.value)
    }

    /// For an enum only: the name of its value, or the number again if it has none.
    pub fn enum_name(&self) -> Option<String> {
        match &self.value {
            Value::Enum(value) => Some(enum_name(value).into_owned()),
            _ => None,
        }
    }

    /// The value as it is listed: with its name if it is an enum.
    pub fn shown(&self) -> String {
        shown_value(&self.value)
    }

    /// `EntityID = 1000`
    pub fn label(&self) -> String {
        format!("{} = {}", self.info.path, self.shown())
    }
}

/// Every field of an entry that has a value, in the order of the Properties window (`MsbQueryMatcher.GetFields`): those
/// of nested classes, and the items of arrays and lists. The entry's own name isn't one of them.
pub fn fields(entry: &dyn MsbEntry, names: &dyn FieldNames) -> Vec<QueryField> {
    let mut fields = Vec::new();
    let _ = Layouts::new(names, Vec::new()).visit(entry, &mut |field| {
        fields.push(field.to_owned());
        ControlFlow::Continue(())
    });
    fields
}

/// The field at a path (`MsbQueryMatcher.GetField`).
pub fn field_at(entry: &dyn MsbEntry, path: &str, names: &dyn FieldNames) -> Option<QueryField> {
    let mut found = None;
    let _ = Layouts::new(names, Vec::new()).visit(entry, &mut |field| {
        if field.info().path != path {
            return ControlFlow::Continue(());
        }
        found = Some(field.to_owned());
        ControlFlow::Break(())
    });
    found
}

/// A field of the entry that is being looked at. Its value is only read when it is asked for.
pub struct FieldRef<'a> {
    listed: &'a Listed,
    place: Place<'a>,
}

#[derive(Clone, Copy)]
enum Place<'a> {
    Field(&'a dyn Object, usize),
    Item(&'a dyn Items, usize),
}

impl FieldRef<'_> {
    pub fn info(&self) -> &Arc<FieldInfo> {
        &self.listed.info
    }

    /// Whether its names passed one of the [`name_tests`](super::QueryFilter::name_tests), by the position of the test.
    pub fn passes(&self, test: usize) -> bool {
        self.listed.passes.get(test).copied().unwrap_or(true)
    }

    pub fn value(&self) -> Value {
        match self.place {
            Place::Field(object, index) => object.get_at(index),
            Place::Item(items, index) => items.get_item(index),
        }
        .unwrap_or_default()
    }

    pub fn to_owned(&self) -> QueryField {
        QueryField { info: self.info().clone(), value: self.value() }
    }
}

pub type FieldVisitor<'a> = dyn FnMut(&FieldRef) -> ControlFlow<()> + 'a;

/// The fields of the entry that is being looked at, for
/// [`QueryFilter::match_fields`](super::QueryFilter::match_fields).
pub struct EntryFields<'a, 'n> {
    pub(super) entry: &'a dyn MsbEntry,
    pub(super) layouts: &'a mut Layouts<'n>,
}

impl EntryFields<'_, '_> {
    /// Goes through the fields in their order until the visitor breaks off.
    pub fn visit(&mut self, visit: &mut FieldVisitor) {
        let _ = self.layouts.visit(self.entry, visit);
    }
}

/// The fields of every type that was met. Paths and names are put together and tested once for each distinct field
/// instead of for each entry, which is most of the work of a search.
pub(super) struct Layouts<'n> {
    cx: Context<'n>,
    /// By the address of the type, which the layout keeps.
    by_type: HashMap<*const TypeDesc, Layout>,
}

struct Context<'n> {
    names: &'n dyn FieldNames,
    tests: Vec<TextTest>,
}

/// A type at one place inside the entries.
struct Layout {
    ty: TypeRef,
    /// The path to it, with a point at the end.
    prefix: String,
    depth: usize,
    /// One for each field of the type. `None` for those that aren't listed.
    slots: Vec<Option<Slot>>,
}

/// What a field of a type was seen to hold.
#[derive(Default)]
struct Slot {
    alt_name: Option<String>,
    value: Option<Listed>,
    items: Vec<Option<Listed>>,
    /// By the position in the list, and the type, as either can differ between entries.
    nested: HashMap<(Option<usize>, *const TypeDesc), Layout>,
}

struct Listed {
    info: Arc<FieldInfo>,
    passes: Box<[bool]>,
}

impl<'n> Layouts<'n> {
    pub fn new(names: &'n dyn FieldNames, tests: Vec<TextTest>) -> Self {
        Self { cx: Context { names, tests }, by_type: HashMap::new() }
    }

    pub fn visit(&mut self, entry: &dyn MsbEntry, visit: &mut FieldVisitor) -> ControlFlow<()> {
        let ty = entry.object_type();
        let layout = self.by_type.entry(&*ty).or_insert_with(|| Layout::new(ty, String::new(), 0, &self.cx));
        layout.visit(entry, &self.cx, visit)
    }
}

impl Layout {
    fn new(ty: TypeRef, prefix: String, depth: usize, cx: &Context) -> Self {
        let slot = |field: &FieldDesc| {
            // The name is matched on its own, and the editor keeps it unique
            let is_name = depth == 0 && field.name == "Name";
            if depth > MAX_DEPTH || is_name || !is_listed(field) {
                return None;
            }
            let known = cx.names.field(&ty.name, &field.name);
            // The file itself writes these
            if known.is_some_and(|known| known.is_index) {
                return None;
            }
            let alt_name = known.and_then(|known| known.alt_name.clone()).filter(|name| !name.is_empty());
            Some(Slot { alt_name, ..Slot::default() })
        };
        let slots = ty.fields.iter().map(slot).collect();
        Self { ty, prefix, depth, slots }
    }

    fn visit(&mut self, object: &dyn Object, cx: &Context, visit: &mut FieldVisitor) -> ControlFlow<()> {
        let Self { ty, prefix, depth, slots } = self;
        for (index, (field, slot)) in ty.fields.iter().zip(slots).enumerate() {
            let Some(slot) = slot else { continue };
            let at = Position { owner: &ty.name, field, prefix, depth: *depth, cx };
            let whole;
            let mut node = object.node_at(index);
            if matches!(node, Node::Leaf) && !is_value(&field.ty) {
                whole = object.get_at(index).unwrap_or_default();
                node = inside(&whole);
            }
            match node {
                Node::Object(nested) => slot.nested(&at, None, nested).visit(nested, cx, visit)?,
                Node::Items(items) => slot.visit_items(&at, items, visit)?,
                Node::Leaf if is_value(&field.ty) => {
                    let Slot { alt_name, value, .. } = slot;
                    let listed = value.get_or_insert_with(|| at.listed(alt_name.as_deref(), None));
                    visit(&FieldRef { listed, place: Place::Field(object, index) })?;
                }
                // Null
                Node::Leaf => {}
            }
        }
        ControlFlow::Continue(())
    }
}

/// Which field a slot is of.
struct Position<'a> {
    owner: &'a str,
    field: &'a FieldDesc,
    prefix: &'a str,
    depth: usize,
    cx: &'a Context<'a>,
}

impl Slot {
    fn visit_items(&mut self, at: &Position, items: &dyn Items, visit: &mut FieldVisitor) -> ControlFlow<()> {
        let holds_values = at.field.ty.element().is_some_and(is_value);
        if holds_values && self.items.len() < items.len() {
            self.items.resize_with(items.len(), || None);
        }
        if holds_values {
            for (index, listed) in self.items.iter_mut().enumerate().take(items.len()) {
                let listed = listed.get_or_insert_with(|| at.listed(self.alt_name.as_deref(), Some(index)));
                visit(&FieldRef { listed, place: Place::Item(items, index) })?;
            }
            return ControlFlow::Continue(());
        }
        for index in 0..items.len() {
            let whole;
            let mut node = items.node_item(index);
            if matches!(node, Node::Leaf) {
                whole = items.get_item(index).unwrap_or_default();
                node = inside(&whole);
            }
            if let Node::Object(nested) = node {
                self.nested(at, Some(index), nested).visit(nested, at.cx, visit)?;
            }
        }
        ControlFlow::Continue(())
    }

    fn nested(&mut self, at: &Position, index: Option<usize>, object: &dyn Object) -> &mut Layout {
        let ty = object.object_type();
        let key: (_, *const TypeDesc) = (index, &*ty);
        self.nested.entry(key).or_insert_with(|| Layout::new(ty, format!("{}.", at.path(index)), at.depth + 1, at.cx))
    }
}

impl Position<'_> {
    fn path(&self, index: Option<usize>) -> String {
        format!("{}{}{}", self.prefix, self.field.name, bracketed(index))
    }

    fn listed(&self, alt_name: Option<&str>, index: Option<usize>) -> Listed {
        let path = self.path(index);
        let name = format!("{}{}", self.field.name, bracketed(index));
        let display_name = alt_name.map_or_else(|| name.clone(), |alt_name| format!("{alt_name}{}", bracketed(index)));
        let passes = self.cx.tests.iter().map(|test| test.matches(&path, &display_name)).collect();
        let ty = match index {
            Some(_) => self.field.ty.element().unwrap_or(&self.field.ty),
            None => &self.field.ty,
        };
        let info = FieldInfo {
            path,
            name,
            display_name,
            owner: self.owner.to_owned(),
            property: self.field.name.to_string(),
            index,
            ty: ty.required().clone(),
        };
        Listed { info: info.into(), passes }
    }
}

fn bracketed(index: Option<usize>) -> String {
    index.map_or_else(String::new, |index| format!("[{index}]"))
}

/// The items of an array can be set even if the array can't.
fn is_listed(field: &FieldDesc) -> bool {
    match field.access {
        Access::ReadWrite | Access::PrivateSet => true,
        Access::ReadOnly => matches!(field.ty.required(), FieldType::Array(..)),
        Access::Hidden => false,
    }
}

/// Whether a type is listed as one value, and not as what is in it.
fn is_value(ty: &FieldType) -> bool {
    !matches!(ty.required(), FieldType::Array(..) | FieldType::List(_) | FieldType::Object(_) | FieldType::AnyOf(..))
}

/// What is in a value that an object only gives as a whole.
fn inside(value: &Value) -> Node<'_> {
    match value {
        Value::Object(object) => Node::Object(&**object),
        Value::Bytes(bytes) => Node::Items(bytes),
        Value::Array(items) => Node::Items(items),
        _ => Node::Leaf,
    }
}
