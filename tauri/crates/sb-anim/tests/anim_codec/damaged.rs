//! Damaged clips fail where they do in C#, and otherwise give the same. Neither takes long or much memory.

use crate::numbers::Numbers;
use crate::quantized::{hash_of, QuantizedCase};
use crate::spline::SplineCase;
use crate::{hash, items, Values};
use sb_anim::spline::{layout, SplineBlocks};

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
            let mut shifted = |&offset: &u32| match numbers.one_in(2) {
                true => numbers.next() >> numbers.below(32),
                false => offset,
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
            times: vec![0.0, 0.5, 1.0, 6.25, 300.0],
        };
        let animation = damaged.animation();
        let values = SplineBlocks::read(&animation, case.big_endian).map(|blocks| damaged.hash(&blocks));
        let written = layout::read(&animation).and_then(|blocks| layout::write(&blocks));
        [values.ok(), written.ok().map(|written| hash(&written.data))]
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
        [QuantizedCase { des, data }.decode().ok().map(|poses| hash_of(&poses))]
    });
}
