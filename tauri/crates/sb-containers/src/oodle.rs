//! Oodle, the proprietary compression library of the newer games. It isn't distributed with Smithbox: it is loaded at
//! run time from the folder given to [`set_folder`], or from the program's own folder.

use libloading::Library;
use sb_io::{Error, Result};
use std::{
    collections::HashMap,
    ffi::c_void,
    path::{Path, PathBuf},
    ptr::null_mut,
    sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError},
};

/// In the order they are tried.
const VERSIONS: [u32; 3] = [6, 8, 9];

const COMPRESSOR_KRAKEN: i32 = 8;
const LEVEL_OPTIMAL2: i32 = 6;

#[repr(C)]
#[derive(Clone, Copy)]
struct CompressOptions {
    verbosity: u32,
    min_match_len: i32,
    seek_chunk_reset: i32,
    seek_chunk_len: i32,
    profile: i32,
    dictionary_size: i32,
    space_speed_tradeoff_bytes: i32,
    max_huffmans_per_chunk: i32,
    send_quantum_crcs: i32,
    max_local_dictionary_size: i32,
    make_long_range_matcher: i32,
    match_table_size_log2: i32,
}

/// The library reads more fields after those above since Oodle 2.8, whatever it is given. Zero is their default, and
/// older versions don't look at them.
#[repr(C)]
struct ExtendedOptions {
    options: CompressOptions,
    newer: [u64; 8],
}

type CompressFn = unsafe extern "system" fn(
    compressor: i32,
    raw: *const u8,
    raw_len: i64,
    compressed: *mut u8,
    level: i32,
    options: *const CompressOptions,
    dictionary_base: *const c_void,
    long_range_matcher: *const c_void,
    scratch: *mut c_void,
    scratch_size: i64,
) -> i64;

type DefaultOptionsFn = unsafe extern "system" fn(compressor: i32, level: i32) -> *const CompressOptions;

type DecompressFn = unsafe extern "system" fn(
    compressed: *const u8,
    compressed_len: i64,
    raw: *mut u8,
    raw_len: i64,
    fuzz_safe: i32,
    check_crc: i32,
    verbosity: i32,
    decode_base: *mut u8,
    decode_base_size: i64,
    callback: *mut c_void,
    callback_user_data: *mut c_void,
    decoder_memory: *mut c_void,
    decoder_memory_size: i64,
    thread_phase: i32,
) -> i64;

/// The functions for buffer sizes take the compressor as an extra first argument since Oodle 2.7.
enum BufferSizes {
    V6 {
        compressed: unsafe extern "system" fn(raw_len: i64) -> i64,
        decoded: unsafe extern "system" fn(raw_len: i64, corruption_possible: i32) -> i64,
    },
    V8 {
        compressed: unsafe extern "system" fn(compressor: i32, raw_len: i64) -> i64,
        decoded: unsafe extern "system" fn(compressor: i32, raw_len: i64, corruption_possible: i32) -> i64,
    },
}

struct Oodle {
    compress: CompressFn,
    default_options: DefaultOptionsFn,
    decompress: DecompressFn,
    buffer_sizes: BufferSizes,
    /// Keeps the functions above valid.
    _library: Library,
}

#[derive(Default)]
struct State {
    folder: Option<PathBuf>,
    loaded: HashMap<PathBuf, Arc<Oodle>>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Sets the folder to look for the library in, normally that of a game that has it. The program's own folder is
/// searched after it.
pub fn set_folder(folder: Option<PathBuf>) {
    state().folder = folder;
}

/// The file name of an Oodle version (6, 8 or 9) on this system.
pub fn library_file_name(version: u32) -> String {
    if cfg!(windows) {
        format!("oo2core_{version}_win64.dll")
    } else if cfg!(target_os = "macos") {
        format!("liboo2coremac64.2.{version}.dylib")
    } else {
        format!("liboo2corelinux64.so.{version}")
    }
}

/// Whether a usable library is found, so that Kraken compressed files can be read and written.
pub fn is_available() -> bool {
    load().is_ok()
}

fn load() -> Result<Arc<Oodle>> {
    let mut state = state();
    let state = &mut *state;
    let program = std::env::current_exe().ok().and_then(|path| path.parent().map(Path::to_path_buf));
    let mut problems = Vec::new();
    for version in VERSIONS {
        for folder in state.folder.iter().chain(&program) {
            let path = folder.join(library_file_name(version));
            if let Some(oodle) = state.loaded.get(&path) {
                return Ok(oodle.clone());
            }
            if !path.exists() {
                continue;
            }
            match Oodle::load(&path, version) {
                Ok(oodle) => {
                    let oodle = Arc::new(oodle);
                    state.loaded.insert(path, oodle.clone());
                    return Ok(oodle);
                }
                Err(e) => problems.push(format!(" {} could not be loaded: {e}.", path.display())),
            }
        }
    }
    let names = VERSIONS.map(library_file_name);
    Err(Error::unsupported(format!(
        "Could not find a supported version of the Oodle compression library, which this file needs. It is not \
         distributed with Smithbox: copy {}, {} or {} from the folder of Sekiro, Elden Ring, Armored Core VI or \
         Nightreign.{}",
        names[0],
        names[1],
        names[2],
        problems.concat()
    )))
}

impl Oodle {
    fn load(path: &Path, version: u32) -> Result<Self, libloading::Error> {
        // SAFETY: the file is named as an Oodle library, which has no loading side effects, and the signatures are
        // those of the version it is named after
        unsafe {
            let library = Library::new(path)?;
            Ok(Self {
                compress: *library.get(b"OodleLZ_Compress\0")?,
                default_options: *library.get(b"OodleLZ_CompressOptions_GetDefault\0")?,
                decompress: *library.get(b"OodleLZ_Decompress\0")?,
                buffer_sizes: if version == 6 {
                    BufferSizes::V6 {
                        compressed: *library.get(b"OodleLZ_GetCompressedBufferSizeNeeded\0")?,
                        decoded: *library.get(b"OodleLZ_GetDecodeBufferSize\0")?,
                    }
                } else {
                    BufferSizes::V8 {
                        compressed: *library.get(b"OodleLZ_GetCompressedBufferSizeNeeded\0")?,
                        decoded: *library.get(b"OodleLZ_GetDecodeBufferSize\0")?,
                    }
                },
                _library: library,
            })
        }
    }

    fn compressed_size_needed(&self, raw_len: i64) -> i64 {
        // SAFETY: only computes a size
        unsafe {
            match self.buffer_sizes {
                BufferSizes::V6 { compressed, .. } => compressed(raw_len),
                BufferSizes::V8 { compressed, .. } => compressed(0, raw_len),
            }
        }
    }

    fn decode_size_needed(&self, raw_len: i64) -> i64 {
        // SAFETY: only computes a size
        unsafe {
            match self.buffer_sizes {
                BufferSizes::V6 { decoded, .. } => decoded(raw_len, 1),
                BufferSizes::V8 { decoded, .. } => decoded(0, raw_len, 1),
            }
        }
    }

    fn compress(&self, data: &[u8]) -> Result<Vec<u8>> {
        let mut out = buffer(self.compressed_size_needed(data.len() as i64))?;
        // SAFETY: the output has the size the library asked for, and the options are a copy that outlives the call
        let length = unsafe {
            let options = (self.default_options)(COMPRESSOR_KRAKEN, LEVEL_OPTIMAL2);
            if options.is_null() {
                return Err(Error::invalid_operation("Oodle has no default options for Kraken."));
            }
            let options = ExtendedOptions {
                options: CompressOptions {
                    // Required for the game to not crash
                    seek_chunk_reset: 1,
                    // Already the default, but the games set it as well
                    seek_chunk_len: 0x40000,
                    ..options.read_unaligned()
                },
                newer: [0; 8],
            };
            (self.compress)(
                COMPRESSOR_KRAKEN,
                data.as_ptr(),
                data.len() as i64,
                out.as_mut_ptr(),
                LEVEL_OPTIMAL2,
                (&raw const options).cast(),
                null_mut(),
                null_mut(),
                null_mut(),
                0,
            )
        };
        match usize::try_from(length) {
            Ok(length) if length > 0 && length <= out.capacity() => {
                // SAFETY: the library has written this many bytes
                unsafe { out.set_len(length) };
                Ok(out)
            }
            _ => Err(Error::invalid_operation(format!(
                "Oodle compression failed (result {length}, {} bytes in).",
                data.len()
            ))),
        }
    }

    fn decompress(&self, data: &[u8], uncompressed_size: usize) -> Result<Vec<u8>> {
        let mut out = buffer(self.decode_size_needed(uncompressed_size as i64).max(uncompressed_size as i64))?;
        // SAFETY: the output has the size the library asked for, and fuzz safety keeps it within the input
        let length = unsafe {
            (self.decompress)(
                data.as_ptr(),
                data.len() as i64,
                out.as_mut_ptr(),
                uncompressed_size as i64,
                1, // Fuzz safe
                0, // Don't check the CRC
                0, // No output
                null_mut(),
                0,
                null_mut(),
                null_mut(),
                null_mut(),
                0,
                3, // All phases on this thread
            )
        };
        match usize::try_from(length) {
            Ok(length) if (length > 0 || uncompressed_size == 0) && length <= uncompressed_size => {
                // SAFETY: the library has written this many bytes
                unsafe { out.set_len(length) };
                Ok(out)
            }
            _ => Err(Error::invalid_data(format!(
                "Oodle decompression failed (result {length}, expected {uncompressed_size} bytes). The file may be \
                 damaged."
            ))),
        }
    }
}

/// An empty vector with room for the given size, which may come from a damaged file.
fn buffer(size: i64) -> Result<Vec<u8>> {
    let mut buffer = Vec::new();
    match usize::try_from(size) {
        Ok(size) if buffer.try_reserve_exact(size.max(1)).is_ok() => Ok(buffer),
        _ => Err(Error::invalid_data(format!("There isn't enough memory for {size} bytes of Oodle data."))),
    }
}

/// Compresses with Kraken, as the games do. Fails with [`Error::Unsupported`] without the library.
pub fn compress(data: &[u8]) -> Result<Vec<u8>> {
    load()?.compress(data)
}

/// Decompresses any Oodle data. Fails with [`Error::Unsupported`] without the library.
pub fn decompress(data: &[u8], uncompressed_size: usize) -> Result<Vec<u8>> {
    load()?.decompress(data, uncompressed_size)
}
