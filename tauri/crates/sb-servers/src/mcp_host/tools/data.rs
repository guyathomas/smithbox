//! The data of a file, read only as far as it is needed: the archives in a game's folder have many gigabytes.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};

use hyper::body::Bytes;
use sb_contract::InFile;
use sb_project::vfs::{FileSystem, Source, VfsPath};

use super::super::tool::{ToolError, ToolResult};

/// As much as .NET reads at once. Without a limit the program would end when it is out of memory.
const MAX_WHOLE: u64 = i32::MAX as u64;

pub enum Data {
    OnDisk { file: File, size: u64, path: String },
    Read(Bytes),
}

impl Default for Data {
    fn default() -> Self {
        Self::Read(Bytes::new())
    }
}

impl Data {
    /// `None` when there is no such file.
    pub fn find(files: &dyn FileSystem, path: &VfsPath) -> ToolResult<Option<Self>> {
        let Some(Source::Project(found) | Source::GameFolder(found)) = files.source(path) else {
            return Ok(files.try_read(path)?.map(|data| Self::Read(Bytes::from_owner(data))));
        };
        let file = File::open(&found).in_file(&found)?;
        let size = file.metadata().in_file(&found)?.len();
        Ok(Some(Self::OnDisk { file, size, path: path.to_string() }))
    }

    pub fn size(&self) -> u64 {
        match self {
            Self::OnDisk { size, .. } => *size,
            Self::Read(data) => data.len() as u64,
        }
    }

    pub fn is_too_large(&self) -> bool {
        self.size() > MAX_WHOLE
    }

    /// Less than `count` bytes at the end of the file.
    pub fn part(&self, start: u64, count: usize) -> ToolResult<Bytes> {
        match self {
            Self::OnDisk { file, path, .. } => Ok(read(file, start, count).in_file(path)?.into()),
            Self::Read(data) => {
                let start = usize::try_from(start).unwrap_or(usize::MAX).min(data.len());
                Ok(data.slice(start..start + count.min(data.len() - start)))
            }
        }
    }

    pub fn whole(self) -> ToolResult<Bytes> {
        match &self {
            Self::OnDisk { path, .. } if self.is_too_large() => {
                Err(ToolError::new(format!("{path} is larger than 2 GB, which is too much to read at once.")))
            }
            Self::OnDisk { size, .. } => self.part(0, *size as usize),
            Self::Read(data) => Ok(data.clone()),
        }
    }
}

fn read(mut file: &File, start: u64, count: usize) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    data.try_reserve_exact(count)?;
    file.seek(SeekFrom::Start(start))?;
    file.take(count as u64).read_to_end(&mut data)?;
    Ok(data)
}
