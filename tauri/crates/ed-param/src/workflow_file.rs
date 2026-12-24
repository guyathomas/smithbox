//! A JSON file with the settings of a tool, one of those in the project's `.smithbox/Workflow`.
//!
//! What only the file knows stays in it: keys of a newer version. When something in it can't be read, the rest is used, the
//! user is told, and the file is kept as `.bak` before the next change writes it anew. The C# then starts without settings and
//! writes over it.

use sb_contract::{AppError, Result};
use sb_project::vfs::{ProjectFiles, VfsPath, WriteOptions};
use sb_settings::settings::json;
use serde_json::{Map, Value as Json};

/// The file as it was last read or written.
#[derive(Debug)]
pub(crate) struct WorkflowFile {
    path: &'static str,
    bytes: Option<Vec<u8>>,
    /// It has something that would be lost.
    is_damaged: bool,
}

/// Takes a value out of an object. Notes when it is there and isn't one of its kind.
pub(crate) struct Reader {
    pub is_damaged: bool,
}

impl Reader {
    pub fn take<T>(&mut self, from: &mut Map<String, Json>, key: &str, read: impl Fn(&Json) -> Option<T>) -> Option<T> {
        let value = from.shift_remove(key)?;
        let read = read(&value);
        self.is_damaged |= read.is_none();
        read
    }

    /// C# takes null for an empty one.
    pub fn text(&mut self, from: &mut Map<String, Json>, key: &str) -> Option<String> {
        self.take(from, key, |json| json.as_str().map(str::to_owned).or(json.is_null().then(String::new)))
    }

    pub fn bool(&mut self, from: &mut Map<String, Json>, key: &str) -> Option<bool> {
        self.take(from, key, Json::as_bool)
    }

    /// The items that could be read.
    pub fn list<T>(
        &mut self,
        from: &mut Map<String, Json>,
        key: &str,
        read: impl Fn(&mut Self, Map<String, Json>) -> T,
    ) -> Vec<T> {
        let list = |json: &Json| json.as_array().cloned().or(json.is_null().then(Vec::new));
        let items = self.take(from, key, list).unwrap_or_default();
        items.into_iter().filter_map(|item| self.object(item).map(|item| read(self, item))).collect()
    }

    pub fn object(&mut self, json: Json) -> Option<Map<String, Json>> {
        match json {
            Json::Object(object) => Some(object),
            _ => {
                self.is_damaged = true;
                None
            }
        }
    }
}

impl WorkflowFile {
    pub fn new(path: &'static str) -> Self {
        Self { path, bytes: None, is_damaged: false }
    }

    /// Reads the file again. Gives what is in it and why some of it wasn't understood. Without a file, or with one that is no
    /// object, it is the default.
    pub fn read<T: Default>(
        &mut self,
        files: &ProjectFiles,
        read: impl FnOnce(&mut Reader, Map<String, Json>) -> T,
    ) -> Result<(T, Option<AppError>)> {
        let Some(bytes) = files.project().try_read(&VfsPath::new(self.path)?)? else {
            *self = Self::new(self.path);
            return Ok((T::default(), None));
        };
        let mut reader = Reader { is_damaged: false };
        let (value, problem) = match json::from_str(&json::decode(&bytes)) {
            Ok(json) => (reader.object(json).map(|object| read(&mut reader, object)), None),
            Err(error) => {
                reader.is_damaged = true;
                (None, Some(error))
            }
        };
        let problem =
            problem.or(reader.is_damaged.then(|| AppError::invalid("Some of its values are of another kind")));
        *self = Self { path: self.path, bytes: Some(bytes.to_vec()), is_damaged: reader.is_damaged };
        Ok((value.unwrap_or_default(), problem))
    }

    /// Whether another program wrote it since.
    pub fn has_changed(&self, files: &ProjectFiles) -> Result<bool> {
        Ok(files.project().try_read(&VfsPath::new(self.path)?)?.as_deref() != self.bytes.as_deref())
    }

    pub fn write(&mut self, files: &ProjectFiles, json: String) -> Result<()> {
        let path = VfsPath::new(self.path)?;
        if let Some(old) = self.bytes.as_deref().filter(|_| self.is_damaged) {
            files.write(&path.with_suffix(".bak")?, old, &WriteOptions::NO_COPIES)?;
        }
        let bytes = json.into_bytes();
        files.write(&path, &bytes, &WriteOptions::NO_COPIES)?;
        *self = Self { path: self.path, bytes: Some(bytes), is_damaged: false };
        Ok(())
    }
}
