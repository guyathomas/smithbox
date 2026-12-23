//! Stands in for the proprietary Oodle library, which can't be distributed: has its functions, but only changes the
//! bytes a little. Lets the C# generator and the Rust tests check everything around the library. Compiled with
//! `--cfg oodle6` for the older function signatures.

use std::{ffi::c_void, slice};

const HEADER: usize = 15;

#[repr(C)]
pub struct CompressOptions {
    verbosity: u32,
    min_match_len: i32,
    seek_chunk_reset: i32,
    seek_chunk_len: i32,
    others: [i32; 8],
}

/// The options of the newer versions go on after those above.
const NEWER_OPTIONS: usize = 40;

static DEFAULT_OPTIONS: CompressOptions = CompressOptions {
    verbosity: 0,
    min_match_len: 0,
    seek_chunk_reset: 0,
    seek_chunk_len: 1,
    others: [0, 0, 256, 0, 0, 0x10000, 0, 0x01020304],
};

/// Ignores the arguments, since SoulsFormats doesn't pass any to the newer versions.
#[no_mangle]
pub extern "system" fn OodleLZ_CompressOptions_GetDefault() -> *const CompressOptions {
    &DEFAULT_OPTIONS
}

#[no_mangle]
pub unsafe extern "system" fn OodleLZ_Compress(
    compressor: i32,
    raw: *const u8,
    raw_len: i64,
    compressed: *mut u8,
    level: i32,
    options: *const CompressOptions,
    dictionary: *const c_void,
    long_range_matcher: *const c_void,
    scratch: *mut c_void,
    scratch_size: i64,
) -> i64 {
    if !dictionary.is_null() || !long_range_matcher.is_null() || !scratch.is_null() || scratch_size != 0 {
        return 0;
    }
    // The settings are part of the output, so that a wrong one shows
    // SoulsFormats passes memory that is too short for them; the Rust tests turn this check on
    if std::env::var_os("FAKE_OODLE_CHECKS_OPTIONS").is_some()
        && slice::from_raw_parts(options.add(1).cast::<u8>(), NEWER_OPTIONS).iter().any(|&b| b != 0)
    {
        return 0;
    }
    let options = &*options;
    let mut out = vec![compressor as u8, level as u8, options.seek_chunk_reset as u8];
    out.extend(options.seek_chunk_len.to_le_bytes());
    out.extend(options.others[2].to_le_bytes());
    out.extend(options.others[7].to_le_bytes());
    if raw_len > 0 {
        out.extend(slice::from_raw_parts(raw, raw_len as usize).iter().map(|b| b ^ 0x5A));
    }
    slice::from_raw_parts_mut(compressed, out.len()).copy_from_slice(&out);
    out.len() as i64
}

#[no_mangle]
pub unsafe extern "system" fn OodleLZ_Decompress(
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
) -> i64 {
    let arguments_are_right = (fuzz_safe, check_crc, verbosity, thread_phase) == (1, 0, 0, 3)
        && (decode_base_size, decoder_memory_size) == (0, 0)
        && decode_base.is_null()
        && callback.is_null()
        && callback_user_data.is_null()
        && decoder_memory.is_null();
    if !arguments_are_right || compressed_len != raw_len + HEADER as i64 {
        return 0;
    }
    if raw_len > 0 {
        let compressed = slice::from_raw_parts(compressed.add(HEADER), raw_len as usize);
        for (to, from) in slice::from_raw_parts_mut(raw, raw_len as usize).iter_mut().zip(compressed) {
            *to = from ^ 0x5A;
        }
    }
    raw_len
}

#[cfg(oodle6)]
#[no_mangle]
pub extern "system" fn OodleLZ_GetCompressedBufferSizeNeeded(raw_size: i64) -> i64 {
    raw_size + HEADER as i64
}

#[cfg(oodle6)]
#[no_mangle]
pub extern "system" fn OodleLZ_GetDecodeBufferSize(raw_size: i64, corruption_possible: i32) -> i64 {
    raw_size + i64::from(corruption_possible) * 64
}

#[cfg(not(oodle6))]
#[no_mangle]
pub extern "system" fn OodleLZ_GetCompressedBufferSizeNeeded(_compressor: u8, raw_size: i64) -> i64 {
    raw_size + HEADER as i64
}

#[cfg(not(oodle6))]
#[no_mangle]
pub extern "system" fn OodleLZ_GetDecodeBufferSize(_compressor: u8, raw_size: i64, corruption_possible: i32) -> i64 {
    raw_size + i64::from(corruption_possible) * 64
}
