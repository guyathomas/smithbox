use super::BinderFileHeader;
use crate::{dcx, file::ReadOptions, DcxType};
use memmap2::Mmap;
use sb_io::{Reader, Result};
use std::{
    borrow::Cow,
    fs::File,
    ops::{Deref, DerefMut},
    path::Path,
};

/// The data of a binder that is read file by file.
#[derive(Debug)]
pub enum BinderData {
    Owned(Vec<u8>),
    /// A file on disk, of which only the parts that are read take up memory.
    Mapped(Mmap),
}

impl BinderData {
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        if file.metadata()?.len() == 0 {
            return Ok(Self::Owned(Vec::new()));
        }
        // SAFETY: changing a game file while Smithbox reads it can only give wrong data, which is checked as any other
        // file's is; cutting it short isn't something the games or tools do
        Ok(Self::Mapped(unsafe { Mmap::map(&file)? }))
    }

    pub(super) fn unwrap_dcx(self, options: &ReadOptions) -> Result<(Self, DcxType)> {
        let (data, compression) = match dcx::unwrap_dcx(&self, options)? {
            (Cow::Owned(data), compression) => (Some(data), compression),
            (Cow::Borrowed(_), compression) => (None, compression),
        };
        Ok((data.map_or(self, Self::Owned), compression))
    }
}

impl Deref for BinderData {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            Self::Owned(data) => data,
            Self::Mapped(data) => data,
        }
    }
}

impl From<Vec<u8>> for BinderData {
    fn from(data: Vec<u8>) -> Self {
        Self::Owned(data)
    }
}

/// Reads the headers of a binder at once and the files only when asked. Has the fields of the binder itself, with
/// headers in place of the files: `reader.files[0].name`.
#[derive(Debug)]
pub struct BinderReader<B> {
    binder: B,
    data: BinderData,
    compression: DcxType,
    options: ReadOptions,
}

impl<B> BinderReader<B> {
    pub(super) fn new_with(
        data: BinderData,
        compression: DcxType,
        options: &ReadOptions,
        read: impl FnOnce(&mut Reader) -> Result<B>,
    ) -> Result<Self> {
        let mut br = Reader::new(false, &data);
        br.ignore_asserts = options.ignore_asserts;
        let binder = read(&mut br)?;
        Ok(Self { binder, data, compression, options: *options })
    }

    /// The compression around the whole binder.
    pub fn compression(&self) -> DcxType {
        self.compression
    }

    /// The contents of a file, decompressed if necessary.
    pub fn read_file(&self, file: &BinderFileHeader) -> Result<Cow<'_, [u8]>> {
        Ok(file.contents(&self.data, &self.options)?.0)
    }

    /// The data of a file as it is stored, compressed or not. Cheap to compare between binders.
    pub fn stored_bytes(&self, file: &BinderFileHeader) -> Result<&[u8]> {
        file.stored_bytes(&self.data)
    }
}

impl<B> Deref for BinderReader<B> {
    type Target = B;

    fn deref(&self) -> &B {
        &self.binder
    }
}

impl<B> DerefMut for BinderReader<B> {
    fn deref_mut(&mut self) -> &mut B {
        &mut self.binder
    }
}
