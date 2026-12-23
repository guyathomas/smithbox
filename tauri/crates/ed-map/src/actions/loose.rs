use std::sync::Arc;

use sb_contract::{AppError, Result};
use sb_fields::{FieldPath, Object, Step, Value};
use sb_io::Vector3;
use sb_maps::read::{MapEntry, MapObject};
use sb_msb::ParamId;

use crate::session::EntityData;

/// A copy of what an object holds, to change it before it is in a map.
pub(super) enum Loose {
    Entry(Arc<dyn MapEntry>),
    Object(Arc<dyn MapObject>),
}

impl Loose {
    /// Fails for what is only a view of something else, such as one mesh of a nav mesh file.
    pub fn copy_of(data: &EntityData) -> Result<Self> {
        match data {
            EntityData::Entry(entry) => Ok(Self::Entry(entry.copy_entry())),
            EntityData::Object(object) => Ok(Self::Object(object.copy())),
            _ => Err(no_fields()),
        }
    }

    pub fn get(&self) -> &dyn Object {
        match self {
            Self::Entry(entry) => entry.as_ref(),
            Self::Object(object) => object.as_ref(),
        }
    }

    pub fn get_mut(&mut self) -> Result<&mut dyn Object> {
        let object = match self {
            Self::Entry(entry) => Arc::get_mut(entry).map(|entry| entry as &mut dyn Object),
            Self::Object(object) => Arc::get_mut(object).map(|object| object as &mut dyn Object),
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
        let path: FieldPath = vec![Step::Field("Position".to_owned())].into();
        if matches!(path.get(self.get()), Ok(Value::Vector3(_))) {
            path.set(self.get_mut()?, position.into())?;
        }
        Ok(())
    }

    pub fn is_part(&self) -> bool {
        matches!(self, Self::Entry(entry) if entry.param() == ParamId::Parts)
    }

    pub fn into_data(self) -> EntityData {
        match self {
            Self::Entry(entry) => EntityData::Entry(entry),
            Self::Object(object) => EntityData::Object(object),
        }
    }
}

pub(super) fn name_path() -> FieldPath {
    vec![Step::Field("Name".to_owned())].into()
}

pub(super) fn no_fields() -> AppError {
    AppError::invalid("The object has no fields of its own")
}
