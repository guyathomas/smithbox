use super::BinderFileHeader;
use crate::{dcx, file::ReadOptions, DcxType};
use sb_io::{Reader, Result};
use std::{
    borrow::Cow,
    ops::{Deref, DerefMut},
};

pub(super) fn unwrap_dcx(data: Vec<u8>, options: &ReadOptions) -> Result<(Vec<u8>, DcxType)> {
    let (unwrapped, compression) = match dcx::unwrap_dcx(&data, options)? {
        (Cow::Owned(unwrapped), compression) => (Some(unwrapped), compression),
        (Cow::Borrowed(_), compression) => (None, compression),
    };
    Ok((unwrapped.unwrap_or(data), compression))
}

/// Reads the headers of a binder at once and the files only when asked. Has the fields of the binder itself, with
/// headers in place of the files: `reader.files[0].name`.
///
/// Keeps the binder in memory rather than mapping the file: a mapped file that is saved over ends the process.
#[derive(Debug)]
pub struct BinderReader<B> {
    binder: B,
    data: Vec<u8>,
    compression: DcxType,
    options: ReadOptions,
}

impl<B> BinderReader<B> {
    pub(super) fn new_with(
        data: Vec<u8>,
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
