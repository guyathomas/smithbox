//! BC6H and BC7: decoded as DirectXTex does, and encoded well.

use std::collections::BTreeMap;

use sb_texture::block::{bc6h, bc7};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/bc7");

/// As many as the generator makes for each mode and for each digest.
const BLOCKS_PER_MODE: usize = 4096;
const BLOCKS_PER_DIGEST: usize = 512;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{FIXTURES}/{name}")).unwrap()
}

/// The generator's random numbers.
struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let z = (self.0 ^ self.0 >> 30).wrapping_mul(0xBF58476D1CE4E5B9);
        let z = (z ^ z >> 27).wrapping_mul(0x94D049BB133111EB);
        z ^ z >> 31
    }

    fn block(&mut self) -> [u8; 16] {
        let low = u128::from(self.next());
        (low | u128::from(self.next()) << 64).to_le_bytes()
    }
}

/// Random blocks whose lowest bits are the prefix.
fn random_blocks(seed: u64, prefix: u8, bits: u32) -> Vec<[u8; 16]> {
    let mut random = SplitMix64(seed);
    let mut blocks: Vec<_> = (0..BLOCKS_PER_MODE).map(|_| random.block()).collect();
    for block in &mut blocks {
        block[0] = (u32::from(block[0]) >> bits << bits) as u8 | prefix;
    }
    blocks
}

/// FNV-1a of the pixels of every 512 blocks.
fn digests(blocks: &[[u8; 16]], pixels: impl Fn(&[u8; 16]) -> Vec<u8>) -> Vec<String> {
    let digest = |blocks: &[[u8; 16]]| {
        let bytes = blocks.iter().flat_map(&pixels);
        let hash = bytes.fold(0xCBF29CE484222325, |hash: u64, b| (hash ^ u64::from(b)).wrapping_mul(0x100000001B3));
        format!("{hash:016x}")
    };
    blocks.chunks(BLOCKS_PER_DIGEST).map(digest).collect()
}

fn expected_digests() -> BTreeMap<String, Vec<String>> {
    serde_json::from_slice(&fixture("digests.json")).unwrap()
}

#[test]
fn decodes_bc7_as_directxtex() {
    for sample in fixture("bc7.bin").chunks_exact(16 + 64) {
        let (block, pixels) = sample.split_first_chunk().unwrap();
        assert_eq!(bc7::decode(block).as_flattened(), pixels, "{block:02x?}");
    }

    let expected = expected_digests();
    for mode in 0..=8 {
        // The mode is the number of zero bits before the first one. Eight of them are reserved
        let blocks = random_blocks(mode, (1u32 << mode) as u8, 8.min(mode as u32 + 1));
        let digests = digests(&blocks, |block| bc7::decode(block).as_flattened().to_vec());
        assert_eq!(digests, expected[&format!("bc7 {mode}")], "mode {mode}");
    }
}

#[test]
fn decodes_bc6h_as_directxtex() {
    let bytes = |pixels: [[f32; 4]; 16]| -> Vec<u8> { pixels.iter().flatten().flat_map(|v| v.to_le_bytes()).collect() };
    let expected = expected_digests();

    for (signed, name) in [(false, "unsigned"), (true, "signed")] {
        for sample in fixture(&format!("bc6h_{name}.bin")).chunks_exact(16 + 256) {
            let (block, pixels) = sample.split_first_chunk().unwrap();
            assert_eq!(bytes(bc6h::decode(block, signed)), pixels, "{name} {block:02x?}");
        }

        // 00 and 01 are whole prefixes. The others have 5 bits
        for prefix in (0..32).filter(|prefix| prefix & 3 >= 2 || *prefix < 2) {
            let blocks = random_blocks(100 + u64::from(prefix), prefix, if prefix < 2 { 2 } else { 5 });
            let digests = digests(&blocks, |block| bytes(bc6h::decode(block, signed)));
            assert_eq!(digests, expected[&format!("bc6h {name} {prefix}")], "{name} {prefix:#04x}");
        }
    }
}
