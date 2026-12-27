use std::sync::Arc;

use sb_contract::{AppError, Result};

use super::text::{missing, Text};
use super::{sorted, FileSystem, Listed, Source, Stored, VfsPath};

/// Several file systems as one. The first that has a file gives it; if that fails, so does the read.
pub(super) struct Merged {
    pub order: Vec<Arc<dyn FileSystem>>,
    pub text: Text,
}

impl FileSystem for Merged {
    fn try_read(&self, path: &VfsPath) -> Result<Option<Arc<[u8]>>> {
        for files in &self.order {
            if let Some(data) = files.try_read(path)? {
                return Ok(Some(data));
            }
        }
        Ok(None)
    }

    fn try_read_part(&self, path: &VfsPath, offset: usize, length: usize) -> Result<Option<Vec<u8>>> {
        for files in &self.order {
            if let Some(data) = files.try_read_part(path, offset, length)? {
                return Ok(Some(data));
            }
        }
        Ok(None)
    }

    fn exists(&self, path: &VfsPath) -> bool {
        self.order.iter().any(|files| files.exists(path))
    }

    fn list(&self, folder: &VfsPath) -> Result<Vec<Listed>> {
        let mut listed = Vec::new();
        for files in &self.order {
            listed.extend(files.list(folder)?);
        }
        Ok(sorted(listed))
    }

    fn missing(&self, path: &VfsPath) -> AppError {
        missing(&self.text, path)
    }

    fn source(&self, path: &VfsPath) -> Option<Source> {
        self.order.iter().find_map(|files| files.source(path))
    }

    fn stored(&self, path: &VfsPath) -> Option<Stored> {
        self.order.iter().find_map(|files| files.stored(path))
    }
}
