use crate::dcx::{self, DcxType};
use sb_io::{Reader, Result, SoulsFile};
use std::cell::Cell;

/// The project settings that decide how strictly files are read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReadOptions {
    /// Don't fail when an asserted value differs ("Ignore asserts").
    pub ignore_asserts: bool,
    /// Read a DCX with an unknown header as this type rather than failing ("Apply DCX heuristic").
    /// [`DcxType::fallback_for`] has the type for each game.
    pub dcx_fallback: Option<DcxType>,
}

thread_local! {
    static INNER_DCX_FALLBACK: Cell<Option<DcxType>> = const { Cell::new(None) };
}

/// Runs a read during which the compressed files inside a binder use this fallback as well. A [`SoulsFile`] is given
/// only a reader, which knows nothing of DCX, so it can't be passed along.
pub(crate) fn with_dcx_fallback<T>(fallback: Option<DcxType>, read: impl FnOnce() -> T) -> T {
    struct Restore(Option<DcxType>);
    impl Drop for Restore {
        fn drop(&mut self) {
            INNER_DCX_FALLBACK.set(self.0);
        }
    }
    let _restore = Restore(INNER_DCX_FALLBACK.replace(fallback));
    read()
}

/// The fallback of the read that is going on in this thread.
pub(crate) fn inner_dcx_fallback() -> Option<DcxType> {
    INNER_DCX_FALLBACK.get()
}

/// Whether the data, or what is inside it if it is a DCX, looks like this format.
pub fn is_file<T: SoulsFile>(data: &[u8], options: &ReadOptions) -> bool {
    dcx::unwrap_dcx(data, options).is_ok_and(|(data, _)| T::is(&data))
}

/// Reads a file that may be inside a DCX, together with the compression it had ([`DcxType::None`] without one).
pub fn read_file<T: SoulsFile>(data: &[u8]) -> Result<(T, DcxType)> {
    read_file_with(data, &ReadOptions::default())
}

pub fn read_file_with<T: SoulsFile>(data: &[u8], options: &ReadOptions) -> Result<(T, DcxType)> {
    let (data, compression) = dcx::unwrap_dcx(data, options)?;
    let mut br = Reader::new(false, &data);
    br.ignore_asserts = options.ignore_asserts;
    Ok((with_dcx_fallback(options.dcx_fallback, || T::read_from(&mut br))?, compression))
}

/// Writes a file and compresses it, unless the type is [`DcxType::None`].
pub fn write_file<T: SoulsFile>(file: &T, compression: DcxType) -> Result<Vec<u8>> {
    let data = file.to_bytes()?;
    if compression == DcxType::None {
        Ok(data)
    } else {
        dcx::compress(&data, compression)
    }
}
