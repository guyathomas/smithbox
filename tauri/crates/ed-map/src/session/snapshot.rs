//! A map as it is at one moment, to be written without the lock.

use std::sync::Arc;

use sb_contract::Result;
use sb_fields::{FieldPath, Object, Value};
use sb_maps::read::{MapEntry, MapFile};
use sb_msb::{MissingReference, Msb};

use super::{EntityData, OpenMap};

/// What is written into the MSB of an open map. Taking it copies no objects.
#[derive(Clone)]
pub(super) struct Contents {
    name: String,
    rest: Arc<MapFile>,
    models: Vec<Arc<dyn MapEntry>>,
    /// In the order of the map, with their ids.
    entries: Vec<(u32, Arc<dyn MapEntry>)>,
}

impl Contents {
    pub fn new(map: &OpenMap) -> Self {
        let entry = |id: &u32| match map.entity(*id).ok()?.data() {
            EntityData::Entry(entry) => Some((*id, entry.clone())),
            _ => None,
        };
        Self {
            name: map.name().to_owned(),
            rest: map.rest().clone(),
            models: map.models().iter().filter_map(entry).map(|(_, model)| model).collect(),
            entries: map.objects().iter().filter_map(entry).collect(),
        }
    }

    /// The file with the objects of the map, and a model for every name that a part uses (`SerializeToMSB`).
    ///
    /// The rest is what the map had when it was opened. The C# reads that from the file again, which may have been
    /// changed or deleted since.
    pub fn to_file(&self) -> Result<MapFile> {
        let mut file = MapFile::for_saving(&self.rest);
        for entry in self.models.iter().chain(self.entries.iter().map(|(_, entry)| entry)) {
            file.add_entry(entry.as_ref())?;
        }
        file.rebuild_models(&self.name);
        Ok(file)
    }

    /// The object that a missing reference is in, by its place in `entries`.
    pub fn referrer(&self, missing: &MissingReference) -> Option<(usize, u32, &Arc<dyn MapEntry>)> {
        let of_param = self.entries.iter().enumerate().filter(|(_, (_, entry))| entry.param() == missing.param);
        of_param.map(|(place, (id, entry))| (place, *id, entry)).nth(missing.index)
    }

    /// The bytes of the file for those that read a map which isn't saved. References to names that don't exist keep a
    /// map from being saved, as do models that can't be made from their names. Here they are left empty, so that the
    /// rest can be read.
    pub fn to_readable_bytes(&self) -> Result<Vec<u8>> {
        let file = self.to_file()?;
        let missing = file.missing_references()?;
        if missing.is_empty() {
            return file.to_bytes();
        }
        let mut readable = self.clone();
        for missing in &missing {
            let Some((place, id, entry)) = readable.referrer(missing) else { continue };
            let mut copy = entry.copy_entry();
            if let Some(entry) = Arc::get_mut(&mut copy) {
                // The model of a part counts as well, but not as a reference that the user can clear
                let model = "ModelName".parse::<FieldPath>()?;
                let is_model = model.get(entry).is_ok_and(|name| name.as_str() == Some(&missing.name));
                for path in references_to(entry, &missing.name).into_iter().chain(is_model.then_some(model)) {
                    path.set(entry, Value::Null)?;
                }
            }
            readable.entries[place] = (id, copy);
        }
        readable.to_file()?.to_bytes()
    }
}

/// The fields of an entry that refer to another one by this name.
pub(super) fn references_to(entry: &dyn Object, name: &str) -> Vec<FieldPath> {
    let mut found = Vec::new();
    sb_fields::walk(entry, &mut |path, field, value| {
        if value.as_str() == Some(name) && field.attribute("MSBReference").is_some() {
            found.push(path.clone());
        }
    });
    found
}
