use std::collections::HashSet;
use std::sync::Arc;

use sb_contract::props::Cell;
use sb_contract::{Decoration, HistoryId, Project, ProjectType, PropertyRow, Result, VanillaStatus, Widget};
use sb_core::props::{format, widget_of};
use sb_core::reference_helpers::{add as add_reference, Link};
use sb_fields::Value as Plain;
use sb_havok::reflection::{ArrayShape, Type, TypeKind};
use sb_havok::{HavokDocument, HavokSdk, Items, Record, Value};
use sb_project::project_model::ProjectModel;
use sb_settings::settings::HavokEditorSettings;
use sb_settings::Settings;
use serde_json::json;

use super::behavior::Links;
use super::paths::matrix_size;
use super::search::{leads_to_objects, Search};
use super::values::Kind;
use crate::bank::HavokBank;
use crate::doc_model::{class_of, is_fixed, ClassMeta, Comparison, FieldMeta, HavokDoc, HavokMeta, Place, Step};
use crate::editor_ui::HavokViews;

/// Groups deeper than this, and those behind so many rows, don't open by themselves. A file has objects that lead back to
/// themselves.
const DEEPEST: usize = 48;
const MOST: usize = 5_000;
/// Longer lists are shown in parts.
const PART: usize = 100;

/// The bits of `hkbClipGenerator.m_flags`. They are the same in every SDK, but only some have names for them.
const CLIP_FLAGS: [(i64, &str); 6] = [
    (1, "FLAG_CONTINUE_MOTION_AT_END"),
    (2, "FLAG_SYNC_HALF_CYCLE_IN_PING_PONG_MODE"),
    (4, "FLAG_MIRROR"),
    (8, "FLAG_FORCE_DENSE_POSE"),
    (16, "FLAG_DONT_CONVERT_ANNOTATIONS_TO_TRIGGERS"),
    (32, "FLAG_IGNORE_MOTION"),
];

/// A field of an object or record.
#[derive(Clone)]
pub(super) struct Entry<'a> {
    /// The type that has the field, and its number there.
    pub of: Type<'static>,
    pub field: usize,
    pub ty: Type<'static>,
    /// As C# has it: `m_animationName`.
    pub name: String,
    /// What the page calls it.
    pub label: String,
    pub meta: Option<&'a FieldMeta>,
}

impl Entry<'_> {
    pub fn step(&self) -> Step {
        Step::Field(self.field as u16)
    }
}

/// Which fields the objects of a file show, and by which names.
pub(super) struct Fields<'a> {
    pub document: &'a HavokDocument,
    settings: &'a HavokEditorSettings,
    meta: &'a HavokMeta,
    game: ProjectType,
    sdk: HavokSdk,
}

impl<'a> Fields<'a> {
    fn class(&self, record: &Record) -> Option<&'a ClassMeta> {
        self.meta.class(self.sdk, class_of(record.ty()))
    }

    /// The fields that an object or record shows, in order.
    pub fn of(&self, place: &Place) -> Vec<Entry<'a>> {
        let Some(record) = place.record(self.document) else { return Vec::new() };
        let (of, meta) = (record.ty(), self.class(record));
        let shown = |field: &usize| {
            let member = &of.fields()[*field];
            let (ty, name) = (of.field_type(member), format!("m_{}", member.name));
            let meta = meta.and_then(|meta| meta.field(&name));
            let is_bag = ty.kind() == TypeKind::Array && ty.array_shape() == ArrayShape::PropertyBag;
            let is_hidden = is_bag && !self.settings.HavokEditor_Properties_Display_Property_Bags
                || meta.is_some_and(|meta| {
                    meta.is_raw_data && !self.settings.HavokEditor_Properties_Display_Raw_Data_Fields
                        || !meta.is_in(self.game)
                })
                || matches!(record.get(&member.name), Some(Value::Pointer(None)));
            let community = meta
                .map(|meta| &meta.name)
                .filter(|name| self.settings.HavokEditor_Properties_Display_Community_Names && !name.is_empty());
            let label = community.unwrap_or(&name).clone();
            (!is_hidden).then_some(Entry { of, field: *field, ty, name, label, meta })
        };
        class_of(of).fields.iter().filter_map(shown).collect()
    }
}

/// Where a row is.
struct At<'a> {
    place: Place,
    path: String,
    ty: Type<'static>,
    /// What the field belongs to.
    owner: &'a Place,
    entry: &'a Entry<'a>,
    /// Of an element, also one in a list of lists.
    index: Option<usize>,
    depth: usize,
    /// Only what the search finds is shown of it.
    is_searched: bool,
}

struct Rows<'a> {
    project: &'a Project,
    fields: Fields<'a>,
    comparison: Option<Arc<Comparison>>,
    links: Option<Links<'a>>,
    /// The names that users gave to objects, with the id of the file and its path.
    names: Option<(&'a HavokBank, u32, &'a str)>,
    search: Option<Search>,
    toggled: HashSet<&'a str>,
    /// The objects that the current row is in.
    above: Vec<Place>,
    rows: Vec<PropertyRow>,
}

pub(super) fn rows(
    project: &Project,
    doc: &HavokDoc,
    place: &Place,
    view: Option<u32>,
    open: &[String],
) -> Result<Vec<PropertyRow>> {
    let settings = project.shared.get::<Settings>();
    let meta = HavokMeta::of(&project.shared);
    let bank = project.parts.get::<HavokBank>().ok();
    let file = bank.and_then(|bank| Some((bank, bank.file_of(doc.id)?)));
    let search = view.zip(file).and_then(|(view, (_, (binder, _)))| {
        let view = HistoryId { editor: binder.category.editor(), view };
        // The view can have been closed
        let state = project.parts.get::<HavokViews>().ok()?.get(view).ok()?;
        Search::new(&state.properties.text, state.properties.exact)
    });
    let document = doc.document();
    let is_searched = search.is_some();
    let mut rows = Rows {
        project,
        fields: Fields {
            document,
            settings: &settings.havok_editor,
            meta: &meta,
            game: project.parts.get::<ProjectModel>()?.descriptor.project_type,
            sdk: document.profile.sdk,
        },
        comparison: file.and_then(|(bank, (_, entry))| bank.comparison(project, entry.uid)),
        links: Links::of(
            project,
            doc,
            file.map(|(_, (_, entry))| entry.uid),
            file.map(|(_, (binder, _))| &*binder.name),
        ),
        names: file.map(|(bank, (_, entry))| (bank, entry.uid, &*entry.name)),
        search,
        toggled: open.iter().map(String::as_str).collect(),
        above: vec![place.clone()],
        rows: Vec::new(),
    };
    rows.object(place, "", 0, is_searched);
    Ok(rows.rows)
}

impl Rows<'_> {
    /// The rows of the fields of an object or record.
    fn object(&mut self, object: &Place, path: &str, depth: usize, is_searched: bool) {
        let entries = self.fields.of(object);
        let join = |name: &str| if path.is_empty() { name.to_owned() } else { format!("{path}.{name}") };
        if !is_searched {
            self.community_name(object, join("#name"), depth);
        }
        for entry in &entries {
            let place = object.then(entry.step());
            let by_name = is_searched && self.search.as_mut().is_some_and(|search| search.finds_name(entry));
            let at = At {
                place,
                path: join(&entry.name),
                ty: entry.ty,
                owner: object,
                entry,
                index: None,
                depth,
                is_searched: is_searched && !by_name,
            };
            self.add(at);
        }
    }

    /// `DisplayCommunityNameInput`: the name that users gave to an object that has one of its own.
    fn community_name(&mut self, object: &Place, path: String, depth: usize) {
        let Some((bank, file, name)) = self.names else { return };
        let Some(record) = object.record(self.fields.document) else { return };
        let Some(class) = self.fields.class(record).filter(|class| !class.name_field.is_empty()) else { return };
        let Some(value) = record.get(&class.name_field) else { return };
        let key = Kind::of(
            record
                .ty()
                .field_type(&record.ty().fields()[record.ty().field_index(&class.name_field).unwrap_or_default()]),
        );
        let key = key.and_then(|kind| kind.read(value, None)).map(|parts| parts.iter().map(format).collect::<String>());
        let key = key.unwrap_or_default();
        let given = bank.names.name(name, &key).unwrap_or_default();
        let data = json!({ "file": file, "object": key, "name": given });
        let words = self.project.shared.get::<sb_settings::Localization>();
        let label = words.get("HAVOK_Properties_Community_Name").to_owned();
        self.rows.push(PropertyRow {
            path,
            depth: depth_of(depth),
            help: words.get("HAVOK_Properties_Community_Name_TT").to_owned(),
            ..PropertyRow::new(label, Widget::Custom { name: "havok/name".to_owned(), data }, given)
        });
    }

    fn add(&mut self, at: At) {
        if at.is_searched && !self.finds_in(&at.place, at.ty, at.depth) {
            return;
        }
        if let Some(kind) = Kind::of(at.ty) {
            let Some(value) = at.place.value(self.fields.document) else { return };
            return self.value(&at, &kind, &value, None);
        }
        match at.ty.kind() {
            TypeKind::Record | TypeKind::Pointer => self.group(at),
            TypeKind::Array => match (at.ty.array_shape(), matrix_size(at.ty)) {
                (ArrayShape::Any, _) => self.group(at),
                (ArrayShape::PropertyBag, _) => {
                    let row = self.row(&at, Widget::Group, vec![String::new()]);
                    self.rows.push(row);
                }
                (_, Some(size)) => self.matrix(&at, size),
                _ => self.list(at),
            },
            _ => {}
        }
    }

    fn finds_in(&mut self, place: &Place, ty: Type<'static>, depth: usize) -> bool {
        self.search.as_mut().is_none_or(|search| search.finds_in(&self.fields, place, ty, depth))
    }

    fn status(&self, place: &Place) -> bool {
        let status = self.comparison.as_ref().map(|comparison| comparison.status(self.fields.document, place));
        matches!(status, Some(VanillaStatus::Added | VanillaStatus::Modified))
    }

    /// A row with the names of its field, whose type is the first decoration, as the column of C#.
    fn row(&self, at: &At, widget: Widget, text: Vec<String>) -> PropertyRow {
        let Entry { name, label, meta, .. } = at.entry;
        // `m_events[3]` for a value and `m_events: 3` for an object
        let is_group = matches!(widget, Widget::Group | Widget::List { .. });
        let label = match at.index {
            None => label.clone(),
            Some(index) if is_group => format!("{label}: {index}"),
            Some(index) => format!("{label}[{index}]"),
        };
        let data = json!({
            "type": &*at.ty.identity,
            "shown": self.fields.settings.HavokEditor_Properties_Display_Type_Column,
        });
        PropertyRow {
            path: at.path.clone(),
            label,
            help: meta.map(|meta| meta.description.clone()).unwrap_or_default(),
            depth: depth_of(at.depth),
            cells: vec![Cell { text, differs: self.status(&at.place), ..Cell::default() }],
            decorations: vec![Decoration::Custom { name: "havok/type".to_owned(), data }],
            ..PropertyRow::new(name.clone(), widget, "")
        }
    }

    fn value(&mut self, at: &At, kind: &Kind, value: &Value, row_of: Option<usize>) {
        let Some(parts) = kind.read(value, row_of) else { return };
        let mut text: Vec<_> = parts.iter().map(format).collect();
        let mut widget = match kind.parts {
            0 => widget_of(&kind.ty, &[]).unwrap_or(Widget::Text { multiline: false }),
            count => Widget::Vector {
                labels: ["X", "Y", "Z", "W"][..count].iter().map(|s| (*s).into()).collect(),
                step: kind.step,
            },
        };
        if let Widget::Text { multiline } = &mut widget {
            *multiline = text[0].contains('\n');
        }
        let meta = at.entry.meta.filter(|_| row_of.is_none());
        let flags = match (&kind.ty, meta) {
            (_, Some(FieldMeta { clip_generator_flags: true, .. })) => {
                Some(CLIP_FLAGS.map(|(bit, name)| (bit, name.to_owned())).to_vec())
            }
            (sb_fields::FieldType::Enum(ty), _) if kind.is_flags => {
                Some(ty.options.iter().filter(|o| o.value != 0).map(|o| (o.value, o.name.to_string())).collect())
            }
            _ => None,
        };
        if let (Some(flags), Some(number)) = (flags, parts[0].as_integer()) {
            let choice = |(value, label): (i64, String)| sb_contract::props::Choice { value: value.to_string(), label };
            let options = sb_contract::props::Options::Inline(flags.into_iter().map(choice).collect());
            widget = Widget::Flags { options };
            text = vec![number.to_string()];
        }
        let mut row = self.row(at, widget, text);
        if let Some(meta) = meta {
            if !meta.param_ref.is_empty() {
                add_reference(self.project, &mut row, &Link::param(&*meta.param_ref), &parts[0]);
            }
        }
        if let (Some(links), None) = (&self.links, row_of) {
            links.add(at.owner, &at.entry.name, meta, at.index, &parts[0], &mut row);
        }
        self.rows.push(row);
    }

    /// One row for each of a matrix, which is always open.
    fn matrix(&mut self, at: &At, size: usize) {
        let Some(value) = at.place.value(self.fields.document) else { return };
        let mut row = self.row(at, Widget::Group, vec![String::new()]);
        row.children = size as u32;
        self.can_revert(at, &mut row);
        let is_open = self.is_open(&row.path, true);
        self.rows.push(row);
        for index in (0..size).filter(|_| is_open) {
            let search = self.search.as_ref().filter(|_| at.is_searched);
            if search.is_some_and(|search| !search.finds_row(self.fields.document, &at.place, size, index)) {
                continue;
            }
            let of = At {
                place: at.place.clone(),
                path: format!("{}[{index}]", at.path),
                index: Some(index),
                depth: at.depth + 1,
                ..*at
            };
            self.value(&of, &Kind::of_row(size), &value, Some(index));
        }
    }

    /// Groups are put back only when nothing in them leads to an object: those of the game's file aren't in this one.
    fn can_revert(&self, at: &At, row: &mut PropertyRow) {
        let document = self.fields.document;
        let original = || self.comparison.as_ref()?.original(document, &at.place);
        let is_plain = |value: Option<Value>| value.is_some_and(|value| !leads_to_objects(&value));
        row.read_only = !(row.cells[0].differs && is_plain(original()) && is_plain(at.place.value(document)));
    }

    fn is_open(&self, path: &str, starts_open: bool) -> bool {
        self.toggled.contains(path) != starts_open
    }

    /// An object or a record, or null in a list.
    fn group(&mut self, at: At) {
        let document = self.fields.document;
        let target = at.place.target(document);
        let record = target.as_ref().and_then(|target| target.record(document));
        let text = match (record, at.place.value(document)) {
            (Some(record), _) => class_of(record.ty()).name.to_string(),
            (None, Some(Value::PointedValues(items))) => items.len().to_string(),
            _ => "null".to_owned(),
        };
        let mut row = self.row(&at, Widget::Group, vec![text]);
        let Some(target) = target else {
            row.read_only = true;
            return self.rows.push(row);
        };
        // An object that the user added counts for the field that leads to it
        row.cells[0].differs |= self.status(&target);
        row.children = self.fields.of(&target).len() as u32;
        self.can_revert(&at, &mut row);
        let is_cycle = self.above.contains(&target);
        let starts_open = !is_cycle
            && at.depth < DEEPEST
            && self.rows.len() < MOST
            && (at.is_searched || self.fields.settings.HavokEditor_Properties_Auto_Open_Tree);
        let is_open = self.is_open(&row.path, starts_open) && at.depth < usize::from(u8::MAX);
        self.rows.push(row);
        if is_open {
            self.above.push(target.clone());
            self.object(&target, &at.path, at.depth + 1, at.is_searched && !is_cycle);
            self.above.pop();
        }
    }

    fn list(&mut self, at: At) {
        let document = self.fields.document;
        let Some(element) = at.ty.inherited_sub_type() else { return };
        let count = at.place.items(document).map_or(0, Items::len);
        let mut row = self.row(&at, Widget::list(!is_fixed(at.ty)), vec![count.to_string()]);
        row.children = count as u32;
        self.can_revert(&at, &mut row);
        let is_auto = self.fields.settings.HavokEditor_Properties_Auto_Open_Tree && count <= PART;
        let starts_open = at.depth < DEEPEST && self.rows.len() < MOST && (at.is_searched || is_auto);
        let is_open = self.is_open(&row.path, starts_open) && at.depth < usize::from(u8::MAX);
        self.rows.push(row);
        if !is_open {
            return;
        }
        let shown: Vec<_> = match at.is_searched {
            true => (0..count).filter(|index| self.finds_in(&at.place.item(*index), element, at.depth)).collect(),
            false => (0..count).collect(),
        };
        if shown.len() <= PART {
            return shown.into_iter().for_each(|index| self.item(&at, element, index, at.depth + 1));
        }
        for part in shown.chunks(PART) {
            let (first, last) = (part[0], part[part.len() - 1]);
            let mut row = PropertyRow::new(format!("{first} - {last}"), Widget::Group, "");
            // Not a path to anything, only for what is open
            row.path = format!("{}[{first}-{last}]", at.path);
            row.depth = depth_of(at.depth + 1);
            row.read_only = true;
            row.children = part.len() as u32;
            let is_open = self.is_open(&row.path, false);
            self.rows.push(row);
            if is_open {
                part.iter().for_each(|index| self.item(&at, element, *index, at.depth + 2));
            }
        }
    }

    fn item(&mut self, list: &At, element: Type<'static>, index: usize, depth: usize) {
        self.add(At {
            place: list.place.item(index),
            path: format!("{}[{index}]", list.path),
            ty: element,
            index: Some(index),
            depth,
            ..*list
        });
    }
}

fn depth_of(depth: usize) -> u8 {
    depth.min(usize::from(u8::MAX)) as u8
}

/// The value of an element or field as a number, for what it refers to.
pub(super) fn number(value: &Plain) -> Option<i32> {
    value.as_integer()?.try_into().ok()
}
