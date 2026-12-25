//! The fields of a face, in their groups (`FacePropertiesView.cs`).

use std::collections::{HashMap, HashSet};

use ed_param::bank::ParamDoc;
use ed_param::edit_core::{parse_field, FieldEdit, InputRules, ParamField, SetFields};
use ed_param::ui_fields::{rows_of_fields, ROW};
use ed_preview::composition::{FieldRow, Sex};
use sb_contract::props::{Choice, Options};
use sb_contract::{
    Action, AppError, Cell, Decoration, Description, DocId, Project, PropertyEdit, PropertyProvider, PropertyRow,
    Result, Target, Widget,
};
use sb_core::filter::{Candidate, Filter};
use sb_facegen::solver::NEUTRAL;
use serde_json::json;

use super::words;
use crate::facegen_core::{
    differs, edit_name, group_infos, row_of, FaceFieldInfo, FaceGroup, FaceParams, FaceView, FieldKind, SetKind,
};

/// The source of the faces in the property grid. An object is the id of a row. In view 0 it has only the fields that the search of
/// the editor finds. Its groups start open.
pub const FACE: &str = "facegen/face";

/// A slider: `range` is what the bytes 0 and 255 are in the game, if there is one, and `neutral` the byte that is marked.
const SLIDER: &str = "facegen/slider";

/// How the path of a group begins. After it comes the place of the group.
const GROUP: &str = "group/";

pub struct FaceFields;

/// The face that is edited. Only one is at a time.
struct Shown<'a> {
    project: &'a Project,
    params: FaceParams<'a>,
    doc: &'a ParamDoc,
    row: u32,
    fields: FieldRow<'a>,
    vanilla: Option<FieldRow<'a>>,
}

pub fn group_path(place: usize) -> String {
    format!("{GROUP}{place}")
}

/// The group with a path.
pub fn group_at<'a>(groups: &'a [FaceGroup], path: &str) -> Result<&'a FaceGroup> {
    let place = path.strip_prefix(GROUP).and_then(|place| place.parse::<usize>().ok());
    place
        .and_then(|place| groups.get(place))
        .ok_or_else(|| AppError::not_found(format!("There is no group \"{path}\"")))
}

impl<'a> Shown<'a> {
    fn new(project: &'a Project, target: &Target) -> Result<Self> {
        let [row] = target.objects.as_slice() else {
            return Err(AppError::invalid("The fields are those of one face"));
        };
        let params = FaceParams::of(project)?;
        let (doc, index) = params.find(*row)?;
        let fields = row_of(doc, index);
        let vanilla = params.vanilla(doc, fields.id());
        Ok(Self { project, params, doc, row: *row, fields, vanilla })
    }

    fn differs(&self, field: &str) -> bool {
        differs(self.fields, self.vanilla, field)
    }

    fn text(row: FieldRow, field: &str) -> String {
        row.value(field).map(|value| value.to_string()).unwrap_or_default()
    }

    fn sex(&self) -> Sex {
        self.params.sex_of(self.doc, self.fields.id())
    }

    fn matches(filter: &Filter, info: &FaceFieldInfo) -> bool {
        let control = info.control.as_deref().unwrap_or_default();
        filter.matches(&Candidate::new(&info.names[0]).alias(&info.label).secondary(control))
    }

    fn help(&self, info: &FaceFieldInfo) -> String {
        let words = words(self.project);
        let mut lines = vec![info.names.join(", ")];
        lines.extend(info.caption.as_ref().map(|caption| words.format("FACEGEN_Field_Creator_Caption", &[caption])));
        lines.extend(info.control.as_ref().map(|control| words.format("FACEGEN_Field_FaceGen_Label", &[control])));
        lines.extend(info.description.clone());
        if let Some(vanilla) = self.vanilla.filter(|_| info.names.iter().any(|name| self.differs(name))) {
            let values: Vec<_> = info.names.iter().map(|name| Self::text(vanilla, name)).collect();
            lines.push(words.format("FACEGEN_Field_Vanilla_Value", &[&values.join(", ")]));
        }
        lines.join("\n")
    }

    fn heading(&self, place: usize, group: &FaceGroup, count: usize) -> PropertyRow {
        let mut row = PropertyRow::new(group_path(place), Widget::Group, "");
        row.name.clone_from(&group.title);
        row.label.clone_from(&group.title);
        row.children = u32::try_from(count).unwrap_or(u32::MAX);
        let differs = group.fields.iter().flat_map(|field| &field.names).any(|name| self.differs(name));
        row.cells = vec![Cell { differs, ..Cell::default() }];
        row
    }

    /// `others` are the rows that the Param Editor makes for the fields that are neither an amount nor a part.
    fn field(&self, info: &FaceFieldInfo, sex: Sex, others: &mut HashMap<String, PropertyRow>) -> Option<PropertyRow> {
        let name = &info.names[0];
        let widget = match info.kind {
            FieldKind::Slider => {
                Widget::Custom { name: SLIDER.to_owned(), data: json!({ "range": info.range, "neutral": NEUTRAL }) }
            }
            FieldKind::Color => Widget::Color { alpha: false, max: 255.0 },
            FieldKind::Other if info.is_part => {
                let sex = if sex == Sex::Female { "Female" } else { "Male" };
                Widget::Enum { options: Options::Named(format!("{name}/{sex}")) }
            }
            FieldKind::Other => {
                let row = others.remove(name)?;
                return Some(PropertyRow { depth: 1, label: info.label.clone(), help: self.help(info), ..row });
            }
        };
        let mut row = PropertyRow::new(name.clone(), widget, "");
        row.depth = 1;
        row.label.clone_from(&info.label);
        row.help = self.help(info);
        row.cells = vec![Cell {
            text: info.names.iter().map(|name| Self::text(self.fields, name)).collect(),
            differs: info.names.iter().any(|name| self.differs(name)),
            ..Cell::default()
        }];
        if info.is_part {
            row.decorations.extend(self.missing_part(name, sex));
        }
        Some(row)
    }

    /// Says that the value of a part has no model.
    fn missing_part(&self, name: &str, sex: Sex) -> Option<Decoration> {
        let value = self.fields.value(name)?.to_i32().ok()?;
        let part = self.params.faces.part(name, value, sex);
        let words = words(self.project);
        match &part.model {
            Some(model) if part.is_fallback && part.body.is_none() => {
                let tip = Some(words.format("FACEGEN_Part_Fallback", &[&value, model]));
                Some(Decoration::Hint { text: words.format("FACEGEN_Part_None", &[&value]), tip })
            }
            None if part.body.is_none() => Some(Decoration::hint(words.format("FACEGEN_Part_None", &[&value]))),
            _ => None,
        }
    }

    /// Puts the values of the game's own row into fields.
    fn revert(&self, names: &[String], title: Option<&str>) -> Result<Option<Box<dyn Action>>> {
        let Some(vanilla) = self.vanilla else { return Ok(None) };
        let param = self.doc.param();
        let edit = |name: &String| {
            Some(FieldEdit { row: self.row, field: ParamField::of(param, name)?, value: vanilla.value(name)? })
        };
        let id = self.fields.id();
        let words = words(self.project);
        let name = match title {
            Some(title) => words.format("FACEGEN_Action_Revert_Group", &[&title, &id]),
            None => words.format("FACEGEN_Action_Revert_Field", &[&names[0], &id]),
        };
        self.step(names.iter().filter_map(edit).collect(), name)
    }

    fn step(&self, edits: Vec<FieldEdit>, name: String) -> Result<Option<Box<dyn Action>>> {
        let step = SetFields::new(self.project, edits)?;
        Ok(step.map(|step| Box::new(step.described(Description::new(name))) as Box<dyn Action>))
    }
}

impl PropertyProvider for FaceFields {
    fn rows(&self, project: &Project, target: &Target, open: &[String]) -> Result<Vec<PropertyRow>> {
        let shown = Shown::new(project, target)?;
        let groups = group_infos(project, &shown.params, shown.doc);
        let search = target.view.map(|_| Ok::<_, AppError>(project.parts.get::<FaceView>()?.fields())).transpose()?;
        let search = search.unwrap_or_default();
        let filter = Filter::parse(search.text.trim(), search.exact);
        let closed: HashSet<_> = open.iter().map(String::as_str).collect();
        let sex = shown.sex();

        let mut found = Vec::new();
        for (place, group) in groups.iter().enumerate() {
            let fields: Vec<_> = group.fields.iter().filter(|field| Shown::matches(&filter, field)).collect();
            if !fields.is_empty() {
                let is_open = !closed.contains(group_path(place).as_str());
                found.push((shown.heading(place, group, fields.len()), if is_open { fields } else { Vec::new() }));
            }
        }
        let others = found.iter().flat_map(|(_, fields)| fields);
        let others = others.filter(|field| field.kind == FieldKind::Other && !field.is_part);
        let others: Vec<_> = others.map(|field| field.names[0].as_str()).collect();
        let others = if others.is_empty() { Vec::new() } else { rows_of_fields(project, shown.row, &others)? };
        let mut others = others.into_iter().map(|row| (row.name.clone(), row)).collect();
        let mut rows = Vec::new();
        for (heading, fields) in found {
            rows.push(heading);
            rows.extend(fields.into_iter().filter_map(|field| shown.field(field, sex, &mut others)));
        }
        Ok(rows)
    }

    fn action(&self, project: &Project, target: &Target, edit: &PropertyEdit) -> Result<Option<Box<dyn Action>>> {
        let shown = Shown::new(project, target)?;
        let groups = group_infos(project, &shown.params, shown.doc);
        let path = edit.path();
        if path.starts_with(GROUP) {
            let PropertyEdit::Revert { .. } = edit else {
                return Err(AppError::invalid("A group has no value of its own"));
            };
            let group = group_at(&groups, path)?;
            let names: Vec<_> = group.fields.iter().flat_map(|field| field.names.iter().cloned()).collect();
            return shown.revert(&names, Some(&group.title));
        }
        let info = groups.iter().flat_map(|group| &group.fields).find(|field| field.names[0] == path);
        let info = info.ok_or_else(|| AppError::not_found(format!("There is no field \"{path}\"")))?;
        let texts = match edit {
            PropertyEdit::Revert { .. } => return shown.revert(&info.names, None),
            PropertyEdit::Set { text, .. } if info.kind != FieldKind::Other || info.is_part => text,
            // As the Param Editor does it
            _ => {
                let target = Target { source: ROW.to_owned(), objects: vec![shown.row], view: None };
                return project.shared.provider(ROW)?.action(project, &target, edit);
            }
        };
        let mut edits = Vec::new();
        for (name, text) in info.names.iter().zip(texts) {
            let Some(text) = text else { continue };
            let field = ParamField::of(shown.doc.param(), name);
            let field = field.ok_or_else(|| AppError::not_found(format!("There is no field \"{name}\"")))?;
            let value = parse_field(&field, text, InputRules::default(), &words(project))?;
            edits.push(FieldEdit { row: shown.row, field, value });
        }
        let kind = if info.kind == FieldKind::Color { SetKind::Color } else { SetKind::Field };
        let name = edit_name(project, &kind, &[(shown.row, vec![(path.to_owned(), 0.0)])])?;
        shown.step(edits, name)
    }

    fn docs(&self, project: &Project, target: &Target) -> Result<Vec<DocId>> {
        // The first character with the face says of which sex it is
        let shown = Shown::new(project, target)?;
        Ok(crate::facegen_core::docs_of_users(&shown.params))
    }

    /// The parts that `<field>/<sex>` can be.
    fn options(&self, project: &Project, name: &str) -> Result<Vec<Choice>> {
        let unknown = || AppError::not_found(format!("There are no options \"{name}\""));
        let (field, sex) = name.split_once('/').ok_or_else(unknown)?;
        let sex = match sex {
            "Male" => Sex::Male,
            "Female" => Sex::Female,
            _ => return Err(unknown()),
        };
        let choices = FaceParams::of(project)?.faces.choices(field, sex).into_iter();
        let choice =
            |value: i32, models: &str| Choice { value: value.to_string(), label: format!("{value}: {models}") };
        Ok(choices.map(|part| choice(part.value, &part.models)).collect())
    }
}
