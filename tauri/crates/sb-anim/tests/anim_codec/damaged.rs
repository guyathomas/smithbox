//! Damaged clips fail where they do in C#, and otherwise give the same. None of them takes much memory.

use crate::numbers::Numbers;
use crate::quantized::{hash_of, QuantizedCase};
use crate::spline::SplineCase;
use crate::{hash, items, Values};

use sb_anim::quantized::des::Codec;
use sb_anim::quantized::Poses;
use sb_anim::spline::layout::{self, Written};
use sb_anim::spline::SplineBlocks;
use sb_io::Result;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

/// Counts the memory each thread has in use, and the most it had.
struct Counting;

thread_local! {
    static IN_USE: Cell<isize> = const { Cell::new(0) };
    static PEAK: Cell<isize> = const { Cell::new(0) };
}

fn track(change: isize) {
    let in_use = IN_USE.get() + change;
    IN_USE.set(in_use);
    PEAK.set(PEAK.get().max(in_use));
}

// SAFETY: only passes on to the system allocator, and the counters don't allocate.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        track(layout.size() as isize);
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        track(-(layout.size() as isize));
        System.dealloc(pointer, layout);
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Does something that may not take more memory than given.
fn within<T>(limit: usize, action: impl FnOnce() -> T) -> T {
    let before = IN_USE.get();
    PEAK.set(before);
    let result = action();
    let used = (PEAK.get() - before) as usize;
    assert!(used <= limit, "{used} bytes used, more than {limit}");
    result
}

fn read(case: &SplineCase) -> Result<SplineBlocks> {
    let size = case.data.len() + (case.block_offsets.len() + case.float_block_offsets.len()) * 4;
    within((1 << 21) + size * 64, || SplineBlocks::read(&case.animation(), case.big_endian))
}

fn read_layout(case: &SplineCase) -> Result<Written> {
    within((1 << 23) + case.data.len() * 512, || layout::write(&layout::read(&case.animation())?))
}

/// These can have frames without any data, so the limit is that of the values they may have.
fn decode(case: &QuantizedCase) -> Result<Poses> {
    within((1 << 28) + (1 << 22), || case.decode())
}

/// Compares with C#'s hashes of the damaged copies of each case, which are 0 for what fails.
fn compare<C, const N: usize>(
    file: &str,
    cases: impl Iterator<Item = C>,
    mut damage: impl FnMut(&C, &mut Numbers) -> [Option<u32>; N],
) {
    let mut read = 0;
    for (number, (case, expected)) in cases.zip(items(file)).enumerate() {
        let mut hashes = Values(&expected);
        for copy in 0..expected.len() / 4 / N {
            let mut numbers = Numbers::new((number * 1000 + copy + 1) as u64);
            let actual = damage(&case, &mut numbers);
            let expected = [(); N].map(|_| hashes.u32());
            assert_eq!(expected, actual.map(|hash| hash.unwrap_or(0)), "copy {copy} of {number}");
            read += usize::from(actual[0].is_some());
        }
    }
    assert!(read > 100, "only {read} could be read");
}

#[test]
fn damaged_splines_match() {
    compare("spline_damaged.bin", SplineCase::all(), |case, numbers| {
        let change = |value: i32, numbers: &mut Numbers| match numbers.one_in(8) {
            true => value + numbers.below(5) as i32 - 2,
            false => value,
        };
        let shift = |offsets: &[u32], numbers: &mut Numbers| -> Vec<u32> {
            if !numbers.one_in(8) {
                return offsets.to_vec();
            }
            let mut shifted = |&offset: &u32| match numbers.below(3) {
                0 => numbers.next() >> numbers.below(32),
                1 => 0u32.wrapping_sub(numbers.next() % 64),
                _ => offset,
            };
            offsets.iter().map(&mut shifted).collect()
        };
        let damaged = SplineCase {
            data: numbers.damage(&case.data),
            big_endian: case.big_endian,
            track_count: change(case.track_count, numbers),
            float_count: change(case.float_count, numbers),
            block_count: change(case.block_count, numbers),
            block_offsets: shift(&case.block_offsets, numbers),
            float_block_offsets: shift(&case.float_block_offsets, numbers),
            times: vec![0.0, 0.5, 1.0, 6.25, 300.0, f32::NAN],
        };
        let values = read(&damaged).map(|blocks| damaged.hash(&blocks));
        [values.ok(), read_layout(&damaged).ok().map(|written| hash(&written.data))]
    });
}

#[test]
fn damaged_quantized_clips_match() {
    compare("quantized_damaged.bin", QuantizedCase::all(), |case, numbers| {
        let data = numbers.damage(&case.data);
        let des = case.des.map(|(codec, mut fields)| {
            if numbers.one_in(3) {
                let field = numbers.below(fields.len());
                fields[field] += numbers.below(9) as i32 - 4;
            }
            (codec, fields)
        });
        [decode(&QuantizedCase { des, data }).ok().map(|poses| hash_of(&poses))]
    });
}

const OVERLAP: &str = "The clip's blocks overlap too much. It is likely damaged.";

#[test]
fn counts_beyond_the_data_are_refused() {
    let all: Vec<_> = SplineCase::all().filter(|case| case.track_count > 0 && case.float_count > 0).collect();
    let changes: [fn(&mut SplineCase, i32); 3] =
        [|case, n| case.track_count = n, |case, n| case.float_count = n, |case, n| case.block_count = n];
    for mut case in all {
        let (tracks, floats, blocks) = (case.track_count, case.float_count, case.block_count);
        for change in changes {
            for count in [i32::MIN, 1 << 16, 1 << 24, 1 << 29, 1 << 30, i32::MAX] {
                change(&mut case, count);
                // No float tracks or blocks are none to read
                assert!(read(&case).is_err() || count < 0, "{tracks}, {floats} and {blocks}, then {count}");
                assert!(read_layout(&case).is_err() || case.block_count == count, "{count}");
            }
            (case.track_count, case.float_count, case.block_count) = (tracks, floats, blocks);
        }
    }

    for mut case in QuantizedCase::all() {
        let Some((codec, fields)) = case.des else { continue };
        for field in 0..fields.len() {
            for value in [i32::MIN, -1, 1 << 16, 1 << 24, i32::MAX - 1, i32::MAX] {
                let mut fields = fields;
                fields[field] = value;
                case.des = Some((codec, fields));
                let result = decode(&case);
                // The numbers of tracks, frames and dynamic values
                if value > 0 && matches!(field, 0 | 1 | 4) {
                    assert!(result.is_err() || (field, value) == (1, 1 << 16), "field {field} at {value}");
                }
            }
        }
    }
}

#[test]
fn blocks_that_share_their_data_are_refused() {
    let size = 1 << 16;
    let mut case = SplineCase {
        big_endian: false,
        track_count: size / 8,
        float_count: size / 8,
        block_count: 1,
        data: vec![0; size as usize],
        block_offsets: vec![0],
        float_block_offsets: vec![0],
        times: Vec::new(),
    };
    read(&case).unwrap();
    read_layout(&case).unwrap();
    case.block_count = 10_000;
    case.block_offsets = vec![0; 10_000];
    case.float_block_offsets = vec![0; 10_000];
    assert_eq!(read(&case).unwrap_err().to_string(), OVERLAP);
    assert_eq!(read_layout(&case).unwrap_err().to_string(), OVERLAP);
    case.track_count = 0;
    assert_eq!(read(&case).unwrap_err().to_string(), OVERLAP);
    assert_eq!(read_layout(&case).unwrap_err().to_string(), OVERLAP);
}

#[test]
fn blocks_that_share_a_long_spline_are_refused() {
    // One position or float track whose spline has 32768 control points
    let size = 1 << 17;
    for (track_count, float_count, mask) in [(1, 0, 1), (0, 1, 0)] {
        let mut case = SplineCase {
            big_endian: false,
            track_count,
            float_count,
            block_count: 1,
            data: vec![0; size],
            block_offsets: vec![0],
            float_block_offsets: vec![4],
            times: Vec::new(),
        };
        case.data[mask] = 0x10;
        case.data[4..7].copy_from_slice(&[0xFF, 0x7F, 1]);
        read(&case).unwrap();
        read_layout(&case).unwrap();
        case.block_count = 100;
        case.block_offsets = vec![0; 100];
        case.float_block_offsets = vec![4; 100];
        assert_eq!(read(&case).unwrap_err().to_string(), OVERLAP);
        assert_eq!(read_layout(&case).unwrap_err().to_string(), OVERLAP);
    }
}

#[test]
fn wavelet_blocks_that_share_their_data_are_refused() {
    // A header of 1024 bits, all of them 0, and as many values of 8 bits
    let (blocks, block_size, block_bytes) = (1000, 1024, 1024 + 128);
    let index = blocks * 4;
    let mut data = vec![0; (index + block_bytes + 16) as usize];
    let after = index + block_bytes;
    data[after as usize + 8] = 8;
    let fields = [1, 1, block_size, 0, 1, after, after + 4, after + 8, after + 10, 0, index, 0, blocks];
    let error = decode(&QuantizedCase { des: Some((Codec::Wavelet, fields)), data }).unwrap_err();
    assert_eq!(error.to_string(), "The animation's blocks overlap too much. It is likely damaged.");
}

#[test]
fn quantized_clips_have_a_largest_size() {
    // Frames without any data, all of them the same: 28 values of 65535 frames are fine, far more aren't
    let mut data = vec![0; 0x100];
    data[0x06..0x08].copy_from_slice(&u16::MAX.to_le_bytes());
    data[0x02] = 2;
    data[0x04] = 4;
    let poses = QuantizedCase { des: None, data: data.clone() }.decode().unwrap();
    assert_eq!((poses.transforms.len(), poses.floats.len()), (2 * 65535, 4 * 65535));
    // As many more tracks of either kind
    for tracks in [0x03, 0x05] {
        let mut data = data.clone();
        data[tracks] = 0x08;
        let error = decode(&QuantizedCase { des: None, data }).unwrap_err().to_string();
        assert!(error.contains("65535 frames"), "{error}");
    }
    data[0x03] = 0xFF;

    let error = QuantizedCase { des: None, data: data[..0x27].to_vec() }.decode().unwrap_err();
    assert_eq!(error.to_string(), "hkaQuantizedAnimation data is shorter than its header.");
    let error = QuantizedCase { des: None, data: data[..0x28].to_vec() }.decode().unwrap_err();
    assert!(error.to_string().contains("more than any clip needs"), "{error}");
}
