use std::sync::Arc;

use sb_contract::{AppError, Project, Result};
use sb_fields::{FieldPath, Object, Step, Value};
use sb_io::Vector3;
use sb_maps::read::{MapEntry, MapObject};
use sb_msb::ParamId;

use super::rows::LooseRows;
use crate::entities::{own_transform, transform_values, turned_by, Transform};
use crate::session::EntityData;

/// A copy of what an object holds, to change it before it is in a map.
#[derive(Debug, Clone)]
pub(super) enum Loose {
    Entry(Arc<dyn MapEntry>),
    Object(Arc<dyn MapObject>),
    /// Dark Souls II.
    Rows(Box<LooseRows>),
}

impl Loose {
    /// Fails for what is only a view of something else, such as one mesh of a nav mesh file.
    pub fn copy_of(project: &Project, data: &EntityData) -> Result<Self> {
        match data {
            EntityData::Entry(entry) => Ok(Self::Entry(entry.copy_entry())),
            EntityData::Object(object) => Ok(Self::Object(object.copy())),
            EntityData::Rows { .. } => Ok(Self::Rows(Box::new(LooseRows::copy_of(project, data)?))),
            _ => Err(no_fields()),
        }
    }

    pub fn copy(&self) -> Self {
        match self {
            Self::Entry(entry) => Self::Entry(entry.copy_entry()),
            Self::Object(object) => Self::Object(object.copy()),
            Self::Rows(rows) => Self::Rows(rows.clone()),
        }
    }

    pub fn get(&self) -> &dyn Object {
        match self {
            Self::Entry(entry) => entry.as_ref(),
            Self::Object(object) => object.as_ref(),
            Self::Rows(rows) => &rows.fields,
        }
    }

    pub fn get_mut(&mut self) -> Result<&mut dyn Object> {
        let object = match self {
            Self::Entry(entry) => Arc::get_mut(entry).map(|entry| entry as &mut dyn Object),
            Self::Object(object) => Arc::get_mut(object).map(|object| object as &mut dyn Object),
            Self::Rows(rows) => Some(&mut rows.fields as &mut dyn Object),
        };
        object.ok_or_else(|| AppError::internal("A copy of an object is used elsewhere"))
    }

    /// Empty when it has none.
    pub fn name(&self) -> String {
        match name_path().get(self.get()) {
            Ok(Value::String(name)) => name,
            _ => String::new(),
        }
    }

    /// Does nothing when it has no name of its own.
    pub fn set_name(&mut self, name: String) -> Result<()> {
        let path = name_path();
        if path.get(self.get()).is_ok() {
            path.set(self.get_mut()?, Value::String(name))?;
        }
        Ok(())
    }

    /// Does nothing when it has none.
    pub fn set_position(&mut self, position: Vector3) -> Result<()> {
        if let Self::Rows(rows) = self {
            return rows.set_position(position);
        }
        let path: FieldPath = vec![Step::Field("Position".to_owned())].into();
        if matches!(path.get(self.get()), Ok(Value::Vector3(_))) {
            path.set(self.get_mut()?, position.into())?;
        }
        Ok(())
    }

    /// Where it is, relative to its parent.
    pub fn transform(&self) -> Transform {
        match self {
            Self::Rows(rows) => rows.transform(),
            _ => own_transform(self.get()),
        }
    }

    /// Does nothing to what has no place.
    pub fn set_transform(&mut self, to: &Transform, with_scale: bool) -> Result<()> {
        if let Self::Rows(rows) = self {
            return rows.set_transform(to, with_scale);
        }
        for (path, value) in transform_values(self.get(), to, with_scale) {
            path.set(self.get_mut()?, value)?;
        }
        Ok(())
    }

    /// Adds degrees to its rotation, if it has one.
    pub fn turn(&mut self, degrees: Vector3) -> Result<()> {
        if let Self::Rows(rows) = self {
            return rows.turn(degrees);
        }
        if let Some((path, value)) = turned_by(self.get(), degrees) {
            path.set(self.get_mut()?, value)?;
        }
        Ok(())
    }

    pub fn is_part(&self) -> bool {
        matches!(self, Self::Entry(entry) if entry.param() == ParamId::Parts)
    }

    /// Fails for rows, which have to come into the params of a map first.
    pub fn into_data(self) -> Result<EntityData> {
        match self {
            Self::Entry(entry) => Ok(EntityData::Entry(entry)),
            Self::Object(object) => Ok(EntityData::Object(object)),
            Self::Rows(_) => Err(no_fields()),
        }
    }
}

pub(super) fn name_path() -> FieldPath {
    vec![Step::Field("Name".to_owned())].into()
}

pub(super) fn no_fields() -> AppError {
    AppError::invalid("The object has no fields of its own")
}
