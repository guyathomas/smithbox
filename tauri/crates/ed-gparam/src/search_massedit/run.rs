//! Goes through files (`GparamQueryRunner.Run`). It holds the project only to copy what is open.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use sb_contract::{ErrorCode, Project, Result, TaskContext};
use sb_project::project_model::{FileEntry, ProjectModel};
use sb_scripts::gparam::{Gparam, GparamVersion};
use sb_settings::{Localization, Settings};

use super::found::{option_name, part_text, File, Found, Match, Named, Options, Place, Values};
use super::query::{Filter, Level, RowPart, Scope};
use super::search::nothing_selected;
use super::target::Spot;
use crate::gparam_core::{list, GparamAnnotations, GparamDoc, GparamFiles, Reader, ValueRow, ValueType};
use crate::ui::{is_listed, GparamViews};

/// A file to go through.
pub(super) struct Source {
    file: FileEntry,
    alias: String,
    /// The keys of the only group and field to look at.
    group: Option<String>,
    field: Option<String>,
}

impl Source {
    pub fn new(project: &Project, file: &FileEntry) -> Result<Self> {
        let model = project.parts.get::<ProjectModel>()?;
        let alias = model.aliases.gparam(model.descriptor.project_type, &file.name).unwrap_or_default().to_owned();
        Ok(Self { file: file.clone(), alias, group: None, field: None })
    }
}

/// What a scope covers. For a part of the file that a view shows, that has to be selected.
pub(super) fn sources(project: &Project, view: u32, scope: Scope) -> Result<Vec<Source>> {
    if scope == Scope::AllFiles {
        let listed = list(project)?.iter().filter(|file| is_listed(project, file));
        return listed.map(|file| Source::new(project, file)).collect();
    }
    let shown = project.parts.get::<GparamViews>()?.get(view)?.shown(project)?;
    let nothing = || nothing_selected(project, scope);
    let mut source = Source::new(project, &shown.doc.ok_or_else(nothing)?.file)?;
    if scope <= Scope::SelectedGroup {
        source.group = Some(shown.group.ok_or_else(nothing)?.1.key.clone());
    }
    if scope <= Scope::SelectedField {
        source.field = Some(shown.field.ok_or_else(nothing)?.1.key.clone());
    }
    Ok(vec![source])
}

/// The keys of a group and a field.
type FieldKeys = (String, String);

/// What the names of groups and fields are, and those of values. Each is looked up once.
struct Names {
    annotations: GparamAnnotations,
    language: String,
    groups: HashMap<String, String>,
    fields: HashMap<FieldKeys, (String, Option<Arc<Options>>)>,
    enums: HashMap<String, Option<Arc<Options>>>,
}

impl Names {
    fn new(project: &Project) -> Result<Self> {
        Ok(Self {
            annotations: project.parts.get::<GparamAnnotations>()?.clone(),
            language: project.shared.get::<Settings>().gparam_editor.GparamEditor_Annotation_Language.clone(),
            groups: HashMap::new(),
            fields: HashMap::new(),
            enums: HashMap::new(),
        })
    }

    fn group(&mut self, key: &str) -> &str {
        if !self.groups.contains_key(key) {
            let name = self.annotations.group_name(&self.language, key).to_owned();
            self.groups.insert(key.to_owned(), name);
        }
        &self.groups[key]
    }

    fn field(&mut self, group: &str, key: &str) -> &(String, Option<Arc<Options>>) {
        let Self { annotations, language, fields, enums, .. } = self;
        fields.entry((group.to_owned(), key.to_owned())).or_insert_with(|| {
            let note = annotations.field(language, group, key);
            let options = note.map(|note| &note.r#enum).filter(|key| !key.is_empty()).and_then(|key| {
                let known =
                    enums.entry(key.clone()).or_insert_with(|| options(annotations, language, key).map(Arc::new));
                known.clone()
            });
            (note.map_or(key, |note| &note.name).to_owned(), options)
        })
    }
}

/// Those of an enum that have a name.
fn options(annotations: &GparamAnnotations, language: &str, key: &str) -> Option<Options> {
    let mut options = Options::new();
    for option in &annotations.find_enum(key)?.options {
        let (value, name) = (option.key.trim(), option.name(language));
        if !name.is_empty() && option_name(Some(&options), value).is_none() {
            options.push((value.to_owned(), name.to_owned()));
        }
    }
    Some(options)
}

/// A copy of a file.
struct FileCopy {
    groups: Vec<GroupCopy>,
    /// Whether its values have a time of day.
    is_timed: bool,
}

/// A copy of a group, with ids when it is of an open file.
struct GroupCopy {
    spot: Spot,
    name: String,
    fields: Vec<FieldCopy>,
}

struct FieldCopy {
    spot: Spot,
    name: String,
    value_type: ValueType,
    rows: Vec<ValueRow>,
    ids: Vec<u32>,
}

fn copy_doc(doc: &GparamDoc) -> FileCopy {
    let field = |(index, id): (usize, &u32)| {
        let field = doc.field(*id)?;
        let (ids, rows) = doc.rows(*id).map(|(id, row)| (id, row.clone())).unzip();
        let spot = Spot { id: Some(*id), key: field.key.clone(), index };
        Some(FieldCopy { spot, name: field.name.clone(), value_type: field.value_type, rows, ids })
    };
    let group = |(index, id): (usize, &u32)| {
        let group = doc.group(*id)?;
        let spot = Spot { id: Some(*id), key: group.key.clone(), index };
        let fields = group.fields.iter().enumerate().filter_map(field).collect();
        Some(GroupCopy { spot, name: group.name.clone(), fields })
    };
    let groups = doc.groups().iter().enumerate().filter_map(group).collect();
    FileCopy { groups, is_timed: doc.has_time_of_day() }
}

fn from_file(gparam: Gparam) -> FileCopy {
    let is_timed = gparam.version >= GparamVersion::V5;
    let field = |(index, field): (usize, sb_scripts::gparam::Field)| {
        let (value_type, rows) = ValueType::from_file(field.values);
        let spot = Spot { id: None, key: field.key, index };
        FieldCopy { spot, name: field.name, value_type, rows, ids: Vec::new() }
    };
    let group = |(index, group): (usize, sb_scripts::gparam::Param)| GroupCopy {
        spot: Spot { id: None, key: group.key, index },
        name: group.name,
        fields: group.fields.into_iter().enumerate().map(field).collect(),
    };
    FileCopy { groups: gparam.params.into_iter().enumerate().map(group).collect(), is_timed }
}

/// `most` is the number of matches to stop at. What was found until an error or a cancellation is in `found`. A file that can't be read is left out, with a line in the log.
pub(super) fn run(
    cx: &TaskContext,
    filter: &Filter,
    sources: &[Source],
    most: Option<usize>,
    found: &mut Found,
) -> Result<()> {
    let words = cx.shared().get::<Localization>();
    let (reader, names) = cx.read(|project| Ok((Reader::new(project)?, Names::new(project)?)))?;
    let mut finder = Finder { filter, names, most, found };
    for (done, source) in sources.iter().enumerate() {
        cx.progress(done, sources.len())?;
        if !filter.file.matches(&[&source.file.name, &source.alias]) {
            continue;
        }
        cx.message(&source.file.name);
        if filter.level == Level::File {
            finder.add_file(source);
        } else {
            // As it is in the editor, with what is unsaved
            let open = cx.read(|project| {
                let files = project.parts.get::<GparamFiles>()?;
                Ok(files.docs().find(|doc| doc.file.path == source.file.path).map(copy_doc))
            })?;
            let copy = match open.map_or_else(|| reader.read(&source.file).map(from_file), Ok) {
                Ok(copy) => copy,
                Err(error) if error.code == ErrorCode::Cancelled => return Err(error),
                Err(error) => {
                    tracing::error!("{} {error}", words.format("GPARAM_SearchTool_File_Failed", &[&source.file.name]));
                    continue;
                }
            };
            finder.look_in(source, copy);
        }
        if finder.found.is_cut {
            break;
        }
    }
    cx.check()
}

struct Finder<'a> {
    filter: &'a Filter,
    names: Names,
    most: Option<usize>,
    found: &'a mut Found,
}

impl Finder<'_> {
    /// `false` when there is no room for another one.
    fn has_room(&mut self) -> bool {
        self.found.is_cut = self.most.is_some_and(|most| self.found.matches.len() >= most);
        !self.found.is_cut
    }

    fn file(&mut self, source: &Source) -> u32 {
        let is_new = self.found.files.last().is_none_or(|file| file.path != source.file.path);
        if is_new {
            self.found.files.push(File { path: source.file.path.clone(), name: source.file.name.clone() });
        }
        self.found.files.len() as u32 - 1
    }

    fn add_file(&mut self, source: &Source) {
        if self.has_room() {
            let file = self.file(source);
            self.add(Place { file, group: None, field: None, values: Values::none() }, None);
        }
    }

    /// With the rows that were found, or as a match of its own.
    fn add(&mut self, place: Place, rows: Option<Vec<u32>>) {
        let found = &mut *self.found;
        let index = found.places.len() as u32;
        found.places.push(place);
        match rows {
            Some(rows) => found.matches.extend(rows.into_iter().map(|row| Match { place: index, row: Some(row) })),
            None => found.matches.push(Match { place: index, row: None }),
        }
    }

    fn look_in(&mut self, source: &Source, file_copy: FileCopy) {
        let is_timed = file_copy.is_timed;
        for group in file_copy.groups {
            let key = group.spot.key.clone();
            let name = self.names.group(&key).to_owned();
            let is_asked = source.group.as_ref().is_none_or(|only| *only == key);
            if !is_asked || !self.filter.group.matches(&[&key, &group.name, &name]) {
                continue;
            }
            if self.filter.level == Level::Group {
                if !self.has_room() {
                    return;
                }
                let file = self.file(source);
                let group = Some(Named { spot: group.spot, name });
                self.add(Place { file, group, field: None, values: Values::none() }, None);
                continue;
            }
            for field in group.fields {
                self.look_at(source, &group.spot, &name, field, is_timed);
                if self.found.is_cut {
                    return;
                }
            }
        }
    }

    fn look_at(&mut self, source: &Source, group: &Spot, group_name: &str, field: FieldCopy, is_timed: bool) {
        let filter = self.filter;
        let (name, options) = self.names.field(&group.key, &field.spot.key).clone();
        let is_asked = source.field.as_ref().is_none_or(|only| *only == field.spot.key);
        if !is_asked || !filter.field.matches(&[&field.spot.key, &field.name, &name]) {
            return;
        }
        let mut values = Values { value_type: field.value_type, rows: field.rows, ids: field.ids, options, is_timed };
        let mut rows = None;
        if filter.level == Level::Value {
            let mut found = matching(filter, &values);
            if let Some(room) = self.most.map(|most| most - self.found.matches.len()) {
                self.found.is_cut = found.len() > room;
                found.truncate(room);
            }
            if found.is_empty() {
                return;
            }
            rows = Some(found);
        } else {
            if !self.has_room() {
                return;
            }
            (values.rows, values.ids) = Default::default();
        }
        let file = self.file(source);
        let group = Some(Named { spot: group.clone(), name: group_name.to_owned() });
        self.add(Place { file, group, field: Some(Named { spot: field.spot, name }), values }, rows);
    }
}

impl Values {
    fn none() -> Self {
        Self { value_type: ValueType::Int, rows: Vec::new(), ids: Vec::new(), options: None, is_timed: false }
    }
}

/// The indices of the rows that meet all conditions.
fn matching(filter: &Filter, values: &Values) -> Vec<u32> {
    let is_in = |rows: &HashSet<u32>, index: usize| values.ids.get(index).is_some_and(|id| rows.contains(id));
    let rows = values.rows.iter().enumerate().filter(|(index, row)| {
        filter.rows.as_ref().is_none_or(|rows| is_in(rows, *index))
            && filter.values.iter().all(|test| {
                let text = part_text(row, test.part);
                let options = values.options.as_deref().filter(|_| test.part == RowPart::Value);
                test.matches(&text, option_name(options, &text))
            })
    });
    rows.map(|(index, _)| index as u32).collect()
}
