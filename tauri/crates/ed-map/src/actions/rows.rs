//! Dark Souls II: the objects that are rows of the params of a map. An edit changes the params, which the Param Editor
//! shows too, and the map together, so that the params always have what the map shows.

use std::collections::HashSet;
use std::sync::Arc;

use ed_param::bank::{MapParam, ParamBanks};
use ed_param::edit_core::ParamViews;
use sb_contract::{AppError, DocId, Project, Result};
use sb_fields::{Access, FieldDesc, FieldPath, FieldType, ObjectValue, Step, TypeDesc, TypeRef, Value};
use sb_io::Vector3;
use sb_params::{Column, DetachedRow, Param};

use super::step::Change;
use crate::entities::{rows, Transform};
use crate::session::{EntityData, EntityKind, OpenMap};

const ID: &str = "ID";
const NAME: &str = "Name";

/// The params that have the rows of a kind of objects, in the order in which their columns count.
pub(crate) fn params_of(kind: EntityKind) -> &'static [MapParam] {
    match kind {
        EntityKind::DS2Generator => &[MapParam::GeneratorLocation, MapParam::Generator],
        EntityKind::DS2GeneratorRegist => &[MapParam::GeneratorRegist],
        EntityKind::DS2Event => &[MapParam::Event],
        EntityKind::DS2EventLocation => &[MapParam::EventLocation],
        EntityKind::DS2ObjectInstance => &[MapParam::ObjectInstance],
        _ => &[],
    }
}

/// How the C# begins the name of a row that has none. The ID follows.
pub(crate) fn name_start(kind: EntityKind) -> &'static str {
    match kind {
        EntityKind::DS2Generator => "generator_",
        EntityKind::DS2GeneratorRegist => "regist_",
        EntityKind::DS2Event => "event_",
        EntityKind::DS2EventLocation => "eventloc_",
        _ => "objinstance_",
    }
}

fn gone() -> AppError {
    AppError::not_found("The row isn't there any more")
}

fn no_param(param: MapParam, map: &str) -> AppError {
    AppError::not_found(format!("The param {} isn't loaded", param.name(map)))
}

/// The rows that an object has, that of its location first.
pub(crate) fn rows_of(data: &EntityData) -> impl Iterator<Item = u32> {
    let rows = match data {
        EntityData::Rows { row, location } => [*location, Some(*row)],
        _ => [None, None],
    };
    rows.into_iter().flatten()
}

/// The IDs that the rows of a kind have in a map.
pub(super) fn used_ids(project: &Project, map: &OpenMap, kind: EntityKind) -> HashSet<i32> {
    let Ok(params) = project.parts.get::<ParamBanks>() else { return HashSet::new() };
    let docs = params_of(kind).iter().filter_map(|param| params.primary.map_param(*param, map.name()));
    docs.flat_map(|doc| doc.param().rows()).map(|row| row.id).collect()
}

/// The one after the greatest, or 0 without any (`CreateDS2Row`).
pub(super) fn next_id(used: &HashSet<i32>) -> i32 {
    match used.iter().max() {
        Some(max) => max.checked_add(1).or_else(|| (0..i32::MAX).find(|id| !used.contains(id))).unwrap_or_default(),
        None => 0,
    }
}

/// The ID itself when it is free, or else the next one. It is taken then.
pub(super) fn free_id(used: &mut HashSet<i32>, id: i32) -> i32 {
    let id = if used.contains(&id) { next_id(used) } else { id };
    used.insert(id);
    id
}

/// A copy of the rows of an object, with the columns of both as fields of one object.
#[derive(Debug, Clone)]
pub(super) struct LooseRows {
    kind: EntityKind,
    pub fields: ObjectValue,
    rows: Vec<(MapParam, DetachedRow)>,
}

impl LooseRows {
    pub fn copy_of(project: &Project, data: &EntityData) -> Result<Self> {
        let params = project.parts.get::<ParamBanks>()?;
        let mut rows = Vec::new();
        for row in rows_of(data) {
            let (doc, index) = params.find(row).ok_or_else(gone)?;
            rows.push((MapParam::of_name(&doc.name).ok_or_else(gone)?, doc.param(), index));
        }
        let kind = match rows.first().ok_or_else(gone)?.0 {
            MapParam::Generator | MapParam::GeneratorLocation => EntityKind::DS2Generator,
            MapParam::GeneratorRegist => EntityKind::DS2GeneratorRegist,
            MapParam::Event => EntityKind::DS2Event,
            MapParam::EventLocation => EntityKind::DS2EventLocation,
            MapParam::ObjectInstance => EntityKind::DS2ObjectInstance,
        };
        Self::of_rows(kind, rows)
    }

    /// New rows of a kind, with zeros in every field.
    pub fn new(project: &Project, map: &OpenMap, kind: EntityKind, id: i32) -> Result<Self> {
        let params = project.parts.get::<ParamBanks>()?;
        let mut new = Vec::new();
        for param in params_of(kind) {
            let doc = params.primary.map_param(*param, map.name()).ok_or_else(|| no_param(*param, map.name()))?;
            let mut with_row = Param::new_like(doc.param());
            with_row.add_row(doc.param().new_row(id, Some(format!("{}{id}", name_start(kind)))))?;
            new.push((*param, with_row));
        }
        Self::of_rows(kind, new.iter().map(|(param, rows)| (*param, rows, 0)).collect())
    }

    fn of_rows(kind: EntityKind, rows: Vec<(MapParam, &Param, usize)>) -> Result<Self> {
        let mut detached = Vec::with_capacity(rows.len());
        let (mut types, mut values, mut seen) = (Vec::new(), Vec::new(), HashSet::new());
        let mut add = |name: &str, value: Value| {
            if seen.insert(name.to_owned()) {
                types.push(field(name, &value));
                values.push(value);
            }
        };
        for (_, param, index) in &rows {
            for column in param.columns() {
                if let Some(field) = param.field(column) {
                    add(&field.internal_name, rows::to_field_value(param.value(*index, column)?));
                }
            }
        }
        for (at, (param, of, index)) in rows.into_iter().enumerate() {
            let row = of.copy_row(index)?;
            if at == 0 {
                add(ID, row.id.into());
                add(NAME, row.name.clone().unwrap_or_default().into());
            }
            detached.push((param, row));
        }
        let ty = TypeDesc { name: format!("{kind:?}").into(), variant_of: None, fields: types };
        Ok(Self { kind, fields: ObjectValue { ty: TypeRef::Shared(Arc::new(ty)), fields: values }, rows: detached })
    }

    fn set(&mut self, name: &str, value: Value) -> Result<()> {
        path(name).set(&mut self.fields, value)?;
        Ok(())
    }

    pub fn id(&self) -> i32 {
        match self.fields.get(ID) {
            Some(Value::I32(id)) => *id,
            _ => 0,
        }
    }

    /// Gives another ID. A name with the old one in it, as rows without a name get, has the new one then.
    pub fn renumber(&mut self, id: i32) -> Result<()> {
        let start = name_start(self.kind);
        let is_by_id = matches!(self.fields.get(NAME), Some(Value::String(name)) if name.is_empty()
            || name.strip_prefix(start).is_some_and(|number| number == self.id().to_string()));
        if is_by_id {
            self.set(NAME, format!("{start}{id}").into())?;
        }
        self.set(ID, id.into())
    }

    fn number(&self, name: &str) -> Option<f32> {
        match self.fields.get(name)? {
            Value::F32(value) => Some(*value),
            _ => None,
        }
    }

    pub fn transform(&self) -> Transform {
        rows::transform(self.kind, |column| self.number(column))
    }

    pub fn set_position(&mut self, position: Vector3) -> Result<()> {
        self.set_present(rows::position_columns(position))
    }

    /// The size is only that of the place of an event.
    pub fn set_transform(&mut self, to: &Transform, with_scale: bool) -> Result<()> {
        self.set_present(rows::transform_columns(to))?;
        if with_scale && self.kind == EntityKind::DS2EventLocation {
            self.set_present(rows::scale_columns(to.scale))?;
        }
        Ok(())
    }

    pub fn set_scale(&mut self, scale: Vector3) -> Result<()> {
        self.set_present(rows::scale_columns(scale))
    }

    /// Adds degrees to the angles.
    pub fn turn(&mut self, degrees: Vector3) -> Result<()> {
        let turned = rows::ROTATION.into_iter().zip([degrees.x, degrees.y, degrees.z]);
        let turned: Vec<_> = turned.filter_map(|(name, angle)| Some((name, self.number(name)? + angle))).collect();
        self.set_present(turned)
    }

    fn set_present(&mut self, columns: impl IntoIterator<Item = (&'static str, f32)>) -> Result<()> {
        for (name, value) in columns {
            if self.number(name).is_some() {
                self.set(name, value.into())?;
            }
        }
        Ok(())
    }

    /// The rows for the params of a map, with new ids, and the object that shows them.
    pub fn into_rows(self, project: &Project, map: &str) -> Result<(EntityData, Vec<NewRow>)> {
        let params = project.parts.get::<ParamBanks>()?;
        let (id, name) = (self.id(), self.fields.get(NAME).and_then(Value::as_str).unwrap_or_default().to_owned());
        let mut written = HashSet::new();
        let mut new = Vec::with_capacity(self.rows.len());
        for (param, mut row) in self.rows {
            let doc = params.primary.map_param(param, map).ok_or_else(|| no_param(param, map))?;
            row.id = id;
            row.name = Some(name.clone());
            let mut with_row = Param::new_like(doc.param());
            with_row.add_row(row)?;
            for column in doc.param().columns() {
                let Some(field) = doc.param().field(column) else { continue };
                let Some(value) =
                    self.fields.get(&field.internal_name).filter(|_| written.insert(&field.internal_name))
                else {
                    continue;
                };
                // What is the same stays as it is, with what is behind the end of a text
                if rows::to_field_value(with_row.value(0, column)?) != *value {
                    with_row.set_value(0, column, &to_param_value(value, column)?)?;
                }
            }
            new.push(NewRow { doc: doc.id, id: project.new_id(), row: with_row.copy_row(0)? });
        }
        let data = match new.as_slice() {
            [location, row] => EntityData::Rows { row: row.id, location: Some(location.id) },
            [row] => EntityData::Rows { row: row.id, location: None },
            _ => return Err(gone()),
        };
        Ok((data, new))
    }
}

/// A row that isn't in its param yet.
#[derive(Debug, Clone)]
pub(super) struct NewRow {
    pub doc: DocId,
    pub id: u32,
    pub row: DetachedRow,
}

fn path(name: &str) -> FieldPath {
    vec![Step::Field(name.to_owned())].into()
}

fn field(name: &str, value: &Value) -> FieldDesc {
    let ty = match value {
        Value::I8(_) => FieldType::I8,
        Value::U8(_) => FieldType::U8,
        Value::I16(_) => FieldType::I16,
        Value::U16(_) => FieldType::U16,
        Value::I32(_) => FieldType::I32,
        Value::U32(_) => FieldType::U32,
        Value::F32(_) => FieldType::F32,
        Value::F64(_) => FieldType::F64,
        Value::Bytes(bytes) => FieldType::Array(Box::new(FieldType::U8), bytes.len()),
        _ => FieldType::String,
    };
    let default = value.clone();
    FieldDesc { name: name.to_owned().into(), ty, default, attributes: Vec::new(), access: Access::ReadWrite }
}

fn to_param_value(value: &Value, column: &Column) -> Result<sb_params::Value> {
    use sb_params::Value as Cell;
    let cell = match value {
        Value::I8(value) => Cell::I8(*value),
        Value::U8(value) => Cell::U8(*value),
        Value::I16(value) => Cell::I16(*value),
        Value::U16(value) => Cell::U16(*value),
        Value::I32(value) => Cell::I32(*value),
        Value::U32(value) => Cell::U32(*value),
        Value::F32(value) => Cell::F32(*value),
        Value::F64(value) => Cell::F64(*value),
        Value::String(text) => Cell::Text(text.clone()),
        Value::Bytes(bytes) => return Ok(Cell::Bytes(bytes.clone())),
        value => match value.as_integer().and_then(|whole| i32::try_from(whole).ok()) {
            Some(whole) => Cell::I32(whole),
            None => return Err(AppError::invalid("This can't be the value of a param field")),
        },
    };
    Ok(cell.convert(column.display_type(), column.is_bit_field())?)
}

// The changes of a step

/// What one row of an object gets, or had.
#[derive(Debug, Clone)]
pub(super) enum RowValue {
    Cell(String, sb_params::Value),
    Id(i32),
    Name(Option<String>),
}

/// Where a row goes among those that are in the param then.
#[derive(Debug, Clone, Copy)]
pub(super) enum RowPlace {
    At(usize),
    /// Right after another one. At the end when that isn't there.
    After(u32),
    End,
}

/// The changes of the rows that a new value for an object means. `None` for an object that has fields of its own.
pub(super) fn expanded(project: &Project, data: &EntityData, change: &Change) -> Result<Option<Vec<Change>>> {
    let Change::Set { object, path: at, value } = change else { return Ok(None) };
    if !matches!(data, EntityData::Rows { .. }) {
        return Ok(None);
    }
    let unknown = || AppError::not_found(format!("The object has no field {at}"));
    let mut fields = LooseRows::copy_of(project, data)?.fields;
    at.set(&mut fields, value.clone())?;
    let Some(Step::Field(name)) = at.steps().first() else { return Err(unknown()) };
    let value = fields.get(name).ok_or_else(unknown)?;

    let params = project.parts.get::<ParamBanks>()?;
    let of_row = |row: u32, value: RowValue| Change::Row { object: *object, row, value };
    for row in rows_of(data) {
        let (doc, _) = params.find(row).ok_or_else(gone)?;
        if let Some(column) = doc.param().column(name) {
            let cell = to_param_value(value, column)?;
            return Ok(Some(vec![of_row(row, RowValue::Cell(name.clone(), cell))]));
        }
    }
    let value = match (name.as_str(), value) {
        (ID, Value::I32(id)) => RowValue::Id(*id),
        (NAME, Value::String(text)) => RowValue::Name(Some(text.clone())),
        _ => return Err(unknown()),
    };
    Ok(Some(rows_of(data).map(|row| of_row(row, value.clone())).collect()))
}

/// Sets a value of a row, and gives its param and the old value.
pub(super) fn set(project: &mut Project, row: u32, value: RowValue) -> Result<(DocId, RowValue)> {
    let params = project.parts.get_mut::<ParamBanks>()?;
    let doc = params.doc_of(row).ok_or_else(gone)?;
    let mut edit = params.edit(doc)?;
    let old = match value {
        RowValue::Cell(name, value) => {
            let column = edit.doc().param().column(&name).cloned().ok_or_else(gone)?;
            let old = edit.set(row, &column, &value)?;
            RowValue::Cell(name, old)
        }
        RowValue::Id(id) => RowValue::Id(edit.set_id(row, id)?),
        RowValue::Name(name) => RowValue::Name(edit.set_name(row, name)?),
    };
    Ok((doc, old))
}

/// Puts rows into a param, one after the other.
pub(super) fn insert(project: &mut Project, doc: DocId, rows: &[(RowPlace, u32, DetachedRow)]) -> Result<()> {
    let mut edit = project.parts.get_mut::<ParamBanks>()?.edit(doc)?;
    for (done, (place, id, row)) in rows.iter().enumerate() {
        let count = edit.doc().rows().len();
        // The Param Editor can have taken others out since
        let index = match place {
            RowPlace::At(index) => (*index).min(count),
            RowPlace::After(other) => edit.doc().index(*other).map_or(count, |index| index + 1),
            RowPlace::End => count,
        };
        if let Err(error) = edit.insert(vec![(index, *id, row.clone())]) {
            let added: Vec<_> = rows.iter().take(done).map(|(_, id, _)| *id).collect();
            edit.remove(&added)?;
            return Err(error);
        }
    }
    Ok(())
}

/// Takes rows out of a param, and gives them with their places. Those that aren't there any more are left out.
pub(super) fn remove(project: &mut Project, doc: DocId, rows: &[u32]) -> Result<Vec<Insertion>> {
    let mut edit = project.parts.get_mut::<ParamBanks>()?.edit(doc)?;
    let there: Vec<_> = rows.iter().copied().filter(|row| edit.doc().index(*row).is_some()).collect();
    let removed = edit.remove(&there)?;
    if project.parts.contains::<ParamViews>() {
        ParamViews::deselect(project, &removed);
    }
    Ok(removed.into_iter().map(|(index, id, row)| (RowPlace::At(index), id, row)).collect())
}

/// The rows of an object as they are, for another place in the same params.
pub(super) fn own_rows(project: &Project, data: &EntityData) -> Result<Vec<NewRow>> {
    if !matches!(data, EntityData::Rows { .. }) {
        return Ok(Vec::new());
    }
    let params = project.parts.get::<ParamBanks>()?;
    let own = |id| {
        let (doc, index) = params.find(id).ok_or_else(gone)?;
        Ok(NewRow { doc: doc.id, id, row: doc.param().copy_row(index)? })
    };
    rows_of(data).map(own).collect()
}

/// Takes the rows of objects out of their params.
pub(super) fn removals(project: &Project, map: &OpenMap, objects: &[u32]) -> Result<Vec<Change>> {
    let mut docs: Vec<(DocId, Vec<u32>)> = Vec::new();
    for object in objects {
        for row in rows_of(map.entity(*object)?.data()) {
            let Some(doc) = project.parts.get::<ParamBanks>()?.doc_of(row) else { continue };
            match docs.iter_mut().find(|(other, _)| *other == doc) {
                Some((_, rows)) => rows.push(row),
                None => docs.push((doc, vec![row])),
            }
        }
    }
    Ok(docs.into_iter().map(|(doc, rows)| Change::RemoveRows { doc, rows }).collect())
}

/// A row with its ID in the param and its place.
pub(super) type Insertion = (RowPlace, u32, DetachedRow);

/// The changes that put rows into their params, each param by itself.
#[derive(Default)]
pub(super) struct Insertions(Vec<(DocId, Vec<Insertion>)>);

impl Insertions {
    pub fn add(&mut self, NewRow { doc, id, row }: NewRow, place: RowPlace) {
        let new = (place, id, row);
        match self.0.iter_mut().find(|(other, _)| *other == doc) {
            Some((_, rows)) => rows.push(new),
            None => self.0.push((doc, vec![new])),
        }
    }

    /// Right after the one of these rows that is in a param.
    pub fn after(&self, project: &Project, doc: DocId, rows: &[u32]) -> RowPlace {
        let is_new = |row: &u32| {
            let mut added = self.0.iter().filter(|(other, _)| *other == doc).flat_map(|(_, rows)| rows);
            added.any(|(_, id, _)| id == row)
        };
        let params = project.parts.get::<ParamBanks>().ok();
        let is_in = |row: &&u32| params.and_then(|params| params.doc_of(**row)) == Some(doc) || is_new(row);
        rows.iter().find(is_in).map_or(RowPlace::End, |row| RowPlace::After(*row))
    }

    pub fn finish(self) -> impl Iterator<Item = Change> {
        self.0.into_iter().map(|(doc, rows)| Change::InsertRows { doc, rows })
    }
}
