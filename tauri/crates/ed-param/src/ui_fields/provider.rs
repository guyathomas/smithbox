//! The property providers for the row of a param and for a stay param.

use std::sync::Arc;

use sb_contract::props::Choice;
use sb_contract::{
    Action, AppError, ColumnKind, DocId, Project, ProjectType, PropertyColumn, PropertyEdit, PropertyProvider,
    PropertyRow, Result, Target,
};
use sb_core::app_host;
use sb_params::{Column, ParamDef, Value};
use sb_project::project_model::ProjectModel;
use sb_settings::{Localization, Settings};

use super::fields::{Fields, ID, NAME};
use super::rows::{choices, Rows, Values};
use super::search::{self, Found};
use crate::assets::ParamAssets;
use crate::bank::{ParamBanks, ParamDoc, StayParam};
use crate::edit_core::{parse_field, step_field, FieldEdit, InputRules, ParamField, ParamView, ParamViews, SetFields};

/// The rows of params. Its objects are the ids of rows.
pub const ROW: &str = "param/row";
/// The stay params of Dark Souls III. Its objects are their `uid`s.
pub const STAY: &str = "param/stay";

/// For [`ROW`] and [`STAY`].
pub struct ParamFields;

/// Something with the fields of a param.
#[derive(Clone, Copy)]
pub enum Object<'a> {
    Row(&'a ParamDoc, usize),
    Stay(&'a StayParam),
}

impl<'a> Object<'a> {
    /// In any bank. `NotFound` when it is gone.
    pub fn find(banks: &'a ParamBanks, object: u32) -> Result<Self> {
        let row = banks.find(object).map(|(doc, index)| Self::Row(doc, index));
        let stay = || banks.stay_param(object).map(Self::Stay);
        row.or_else(stay).ok_or_else(|| AppError::not_found("The row isn't there any more"))
    }

    pub fn doc(&self) -> DocId {
        match self {
            Self::Row(doc, _) => doc.id,
            Self::Stay(stay) => stay.id,
        }
    }

    pub fn def(&self) -> Result<&'a Arc<ParamDef>> {
        match self {
            Self::Row(doc, _) => doc.param().applied_paramdef(),
            Self::Stay(stay) => Some(stay.def()),
        }
        .ok_or_else(|| AppError::internal("The param has no paramdef"))
    }

    pub fn columns(&self) -> &'a [Column] {
        match self {
            Self::Row(doc, _) => doc.param().columns(),
            Self::Stay(stay) => stay.columns(),
        }
    }

    /// The object of another bank to compare it with: the row with the same ID, and of several the one in the same place.
    fn in_bank(&self, bank: &'a crate::bank::Bank) -> Option<Self> {
        match self {
            Self::Row(doc, index) => {
                let other = bank.get(&doc.name)?;
                let row = other.rows_with_id(doc.param().rows()[*index].id).nth(doc.occurrence(*index))?;
                Some(Self::Row(other, row))
            }
            Self::Stay(stay) => bank.stay_params().iter().find(|other| other.name == stay.name).map(Self::Stay),
        }
    }

    /// The value of a field that is `column` in `own`. `GetAs`: the params can be of two versions of the game, and then a
    /// field that isn't in the same place isn't the same.
    fn value(&self, field: &ParamField, own: &Self) -> Option<Value> {
        let column = match field {
            ParamField::Column(column) => column,
            _ => {
                let Self::Row(doc, index) = self else { return None };
                return field.value(doc.param(), *index).ok();
            }
        };
        let name = &column.field(own.def().ok()?)?.internal_name;
        let def = self.def().ok()?;
        let is_same = |other: &&Column| {
            other.byte_offset() == column.byte_offset()
                && other.bit_offset() == column.bit_offset()
                && other.field(def).is_some_and(|field| field.internal_name == *name)
        };
        let column = self.columns().iter().find(is_same)?;
        match self {
            Self::Row(doc, index) => doc.param().value(*index, column).ok(),
            Self::Stay(stay) => stay.value(column).ok(),
        }
    }
}

/// The objects of a target, and what each column after the first shows.
struct Shown<'a> {
    view: Option<(u32, &'a ParamView)>,
    /// At least one, all of one param.
    edited: Vec<Object<'a>>,
    vanilla: Option<Object<'a>>,
    columns: Vec<OtherColumn<'a>>,
}

struct OtherColumn<'a> {
    kind: ColumnKind,
    label: String,
    object: Option<Object<'a>>,
    is_shown: bool,
}

impl<'a> Shown<'a> {
    fn new(project: &'a Project, target: &Target) -> Result<Self> {
        let banks = project.parts.get::<ParamBanks>()?;
        let views = project.parts.get::<ParamViews>()?;
        let edited = target.objects.iter().map(|object| Object::find(banks, *object)).collect::<Result<Vec<_>>>()?;
        let first = *edited.first().ok_or_else(|| AppError::invalid("There is no row to show"))?;
        if edited.iter().any(|object| object.doc() != first.doc()) {
            return Err(AppError::invalid("The rows are of several params"));
        }
        let view = target.view.and_then(|view| Some((view, views.get(view).ok()?)));
        let vanilla = first.in_bank(&banks.vanilla);

        let settings = project.shared.get::<Settings>();
        let words = project.shared.get::<Localization>();
        let mut columns = vec![OtherColumn {
            kind: ColumnKind::Vanilla,
            label: words.get("PARAM_FieldWindow_Col_Vanilla").to_owned(),
            object: vanilla,
            is_shown: settings.param_editor.Param_ShowVanillaColumn,
        }];
        if let Object::Row(..) = first {
            columns.extend(banks.others.iter().map(|bank| OtherColumn {
                kind: ColumnKind::Other,
                label: bank.name().to_owned(),
                object: first.in_bank(bank),
                is_shown: settings.param_editor.Param_ShowAuxColumn,
            }));
            // It can have been deleted
            let compared = view.and_then(|(_, view)| Object::find(banks, view.compare_row()?).ok());
            columns.extend(compared.map(|object| {
                let id = match object {
                    Object::Row(doc, index) => doc.param().rows()[index].id,
                    Object::Stay(_) => 0,
                };
                OtherColumn {
                    kind: ColumnKind::Compared,
                    label: words.format("PARAM_FieldWindow_Col_Compared", &[&id]),
                    object: Some(object),
                    is_shown: true,
                }
            }));
        }
        Ok(Self { view, edited, vanilla, columns })
    }

    fn values(&self, field: &ParamField) -> Values {
        let own = &self.edited[0];
        let of = |object: &Option<Object>| object.and_then(|object| object.value(field, own));
        Values {
            edited: self.edited.iter().map(|object| object.value(field, own)).collect(),
            vanilla: of(&self.vanilla),
            columns: self.columns.iter().map(|column| (column.kind, of(&column.object))).collect(),
        }
    }
}

/// The names of the pinned fields of a param.
pub fn pins(project: &Project, param: &str) -> Result<Vec<String>> {
    Ok(app_host::descriptor(project)?.pinned_fields.get(param).cloned().unwrap_or_default())
}

fn game(project: &Project) -> Result<ProjectType> {
    Ok(project.parts.get::<ProjectModel>()?.descriptor.project_type)
}

/// The field that a row of the grid is for.
pub fn field_at(object: &Object, path: &str) -> Result<ParamField> {
    if let (Object::Row(..), ID | NAME) = (object, path) {
        return Ok(if path == ID { ParamField::Id } else { ParamField::Name });
    }
    let paths = super::fields::paths(object.def()?, object.columns());
    let column = paths.iter().position(|other| other == path);
    let column = column.ok_or_else(|| AppError::not_found(format!("There is no field \"{path}\"")))?;
    Ok(ParamField::Column(object.columns()[column]))
}

/// The columns of the fields with the name of the one at a path: the C# takes a name for all fields that have it.
pub fn fields_named(object: &Object, path: &str) -> Result<Vec<ParamField>> {
    let ParamField::Column(column) = field_at(object, path)? else { return Ok(vec![field_at(object, path)?]) };
    let def = object.def()?;
    let name = |column: &Column| column.field(def).map(|field| &field.internal_name);
    let same = object.columns().iter().filter(|other| name(other) == name(&column));
    Ok(same.copied().map(ParamField::Column).collect())
}

/// The rows of the grid for these fields of a row, without the other columns, for editors that show some of them their own way.
/// Edits of them go to the provider of [`ROW`]. The names that the row has no field for are left out.
pub fn rows_of_fields(project: &Project, row: u32, names: &[&str]) -> Result<Vec<PropertyRow>> {
    selected_fields(project, row, Some(names), None)
}

/// The fields in paramdef order, with decorators and with padding hidden according to the Param Editor setting.
/// Editors which show one row without the Param Editor's groups can use this and send edits to [`ROW`].
pub fn flat_fields(project: &Project, row: u32, mode: sb_settings::ParamFieldNameMode) -> Result<Vec<PropertyRow>> {
    selected_fields(project, row, None, Some(mode))
}

fn selected_fields(
    project: &Project,
    row: u32,
    names: Option<&[&str]>,
    mode: Option<sb_settings::ParamFieldNameMode>,
) -> Result<Vec<PropertyRow>> {
    let target = Target { source: ROW.to_owned(), objects: vec![row], view: None };
    let shown = Shown::new(project, &target)?;
    let object = shown.edited[0];
    let settings = project.shared.get::<Settings>();
    let words = project.shared.get::<Localization>();
    let assets = project.parts.get::<ParamAssets>()?;
    let custom = mode.map(|mode| {
        let mut editor = settings.param_editor.clone();
        editor.ParamEditor_FieldNameMode = mode;
        editor
    });
    let fields =
        Fields::new(assets, custom.as_ref().unwrap_or(&settings.param_editor), &words, object.def()?, object.columns());
    let columns = vec![false; shown.columns.len()];
    let values = |column: usize| shown.values(&ParamField::Column(fields.columns[column]));
    let rows = Rows { fields: &fields, offsets: false, shown: &columns, values: &values };
    let place = |name: &&str| fields.paths.iter().position(|path| path == name);
    let mut found: Vec<_> = match names {
        Some(names) => names.iter().filter_map(place).map(|column| rows.field(column)).collect(),
        None => (0..fields.columns.len())
            .filter(|column| !fields.is_hidden(*column))
            .map(|column| rows.field(column))
            .collect(),
    };
    for decorator in project.shared.decorators(ROW) {
        decorator.decorate(project, &target, &mut found)?;
    }
    Ok(found)
}

/// Puts the values of the game's own rows into fields of these ones. What the game doesn't have stays.
pub fn reset<'a>(
    banks: &ParamBanks,
    objects: impl Iterator<Item = (u32, Object<'a>)>,
    fields: &[ParamField],
) -> Vec<FieldEdit> {
    let mut edits = Vec::new();
    for (row, object) in objects {
        let Some(vanilla) = object.in_bank(&banks.vanilla) else { continue };
        for field in fields {
            edits.extend(vanilla.value(field, &object).map(|value| FieldEdit { row, field: *field, value }));
        }
    }
    edits
}

impl PropertyProvider for ParamFields {
    fn rows(&self, project: &Project, target: &Target, open: &[String]) -> Result<Vec<PropertyRow>> {
        let shown = Shown::new(project, target)?;
        let object = shown.edited[0];
        let settings = project.shared.get::<Settings>();
        let words = project.shared.get::<Localization>();
        let assets = project.parts.get::<ParamAssets>()?;
        let fields = Fields::new(assets, &settings.param_editor, &words, object.def()?, object.columns());
        let columns: Vec<_> = shown.columns.iter().map(|column| column.is_shown).collect();
        let values = |column: usize| shown.values(&ParamField::Column(fields.columns[column]));
        let rows =
            Rows { fields: &fields, offsets: matches!(object, Object::Row(..)), shown: &columns, values: &values };

        let found = match shown.view {
            Some((view, _)) => search::run(project, view, &fields, target.objects[0], &object)?,
            None => Found::all(&fields),
        };
        let own = |column: usize| {
            let value = object.value(&ParamField::Column(fields.columns[column]), &object);
            value.map(|value| value.to_string()).unwrap_or_default()
        };
        let Object::Row(doc, _) = object else {
            return Ok(rows.arranged(fields.flat(&found.shown)));
        };
        let mut all =
            vec![rows.of_row(NAME, &shown.values(&ParamField::Name)), rows.of_row(ID, &shown.values(&ParamField::Id))];
        let pins_only = shown.view.is_some() && settings.param_editor.Param_PinGroups_ShowOnlyPinnedFields;
        if pins_only || settings.param_editor.ParamEditor_Field_List_Pinned_Stay_Visible {
            let pinned = fields.pinned(&pins(project, &doc.name)?, &found.shown);
            all.extend(pinned.into_iter().map(|column| rows.field(column)));
        }
        // Keep row name and ID as context. External property requests without an
        // editor view still receive all fields, regardless of this display setting.
        if pins_only {
            return Ok(all);
        }
        let arranged = rows.arranged(fields.arrange(game(project)?, &found.shown, open, &own));
        if !arranged.is_empty() {
            // The rows before the first line are those that can stay in place
            all.push(rows.line());
        }
        all.extend(arranged);
        Ok(all)
    }

    fn action(&self, project: &Project, target: &Target, edit: &PropertyEdit) -> Result<Option<Box<dyn Action>>> {
        let banks = project.parts.get::<ParamBanks>()?;
        let objects = target.objects.iter().map(|object| Ok((*object, Object::find(banks, *object)?)));
        let objects = objects.collect::<Result<Vec<_>>>()?;
        let (_, first) = *objects.first().ok_or_else(|| AppError::invalid("There is no row to edit"))?;
        if objects.iter().any(|(_, object)| object.doc() != first.doc()) {
            return Err(AppError::invalid("The rows are of several params"));
        }
        let field = field_at(&first, edit.path())?;
        let settings = project.shared.get::<Settings>();
        let words = project.shared.get::<Localization>();
        let meta = match field {
            ParamField::Column(column) => {
                let meta = project.parts.get::<ParamAssets>()?.meta(&first.def()?.param_type);
                meta.and_then(|meta| meta.fields.get(column.field_index()))
            }
            _ => None,
        };
        let rules = InputRules::of(&settings, meta);

        let edits = match edit {
            PropertyEdit::Set { text, .. } => {
                let Some(text) = text.first().and_then(Option::as_ref) else { return Ok(None) };
                // The words of a checkbox. C# has it beside the number
                let is_word =
                    |word: &str| meta.is_some_and(|meta| meta.is_bool) && text.trim().eq_ignore_ascii_case(word);
                let text = match (is_word("True"), is_word("False")) {
                    (true, _) => "1",
                    (_, true) => "0",
                    _ => text,
                };
                let value = parse_field(&field, text, rules, &words)?;
                objects.iter().map(|(row, _)| FieldEdit { row: *row, field, value: value.clone() }).collect()
            }
            PropertyEdit::Step { steps, .. } => {
                let step = |(row, object): &(u32, Object)| {
                    let old = object.value(&field, &first).ok_or_else(|| AppError::not_found("The field is gone"))?;
                    Ok(FieldEdit { row: *row, field, value: step_field(&field, &old, *steps, rules, &words)? })
                };
                objects.iter().map(step).collect::<Result<_>>()?
            }
            PropertyEdit::Revert { .. } => reset(banks, objects.iter().copied(), &[field]),
            PropertyEdit::Insert { .. } | PropertyEdit::Remove { .. } => {
                return Err(AppError::invalid("A field of a param isn't a list"));
            }
        };
        Ok(SetFields::new(project, edits)?.map(|action| Box::new(action) as Box<dyn Action>))
    }

    fn docs(&self, project: &Project, target: &Target) -> Result<Vec<DocId>> {
        let shown = Shown::new(project, target)?;
        let mut docs = vec![shown.edited[0].doc()];
        // Only the row it is compared with can be edited too
        for column in shown.columns.iter().filter(|column| column.kind == ColumnKind::Compared) {
            docs.extend(column.object.map(|object| object.doc()));
        }
        docs.dedup();
        Ok(docs)
    }

    fn columns(&self, project: &Project, target: &Target) -> Result<Vec<PropertyColumn>> {
        let shown = Shown::new(project, target)?;
        let words = project.shared.get::<Localization>();
        let own =
            PropertyColumn { label: words.get("PARAM_FieldWindow_Col_Project").to_owned(), kind: ColumnKind::Edited };
        let others = shown.columns.into_iter().filter(|column| column.is_shown);
        Ok(std::iter::once(own)
            .chain(others.map(|column| PropertyColumn { label: column.label, kind: column.kind }))
            .collect())
    }

    fn options(&self, project: &Project, name: &str) -> Result<Vec<Choice>> {
        let options = project.parts.get::<ParamAssets>()?.enums.get(name);
        let options = options.ok_or_else(|| AppError::not_found(format!("There are no options \"{name}\"")))?;
        Ok(choices(options, &project.shared.get::<Settings>().param_editor.ParamEditor_Annotation_Language))
    }
}
