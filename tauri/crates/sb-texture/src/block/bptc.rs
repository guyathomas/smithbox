//! What BC6H and BC7 share: how a block's bits are read and written, how pixels are divided into subsets, and the
//! weights between two endpoints.

/// The subset of each pixel for the 64 ways to divide a block in two, 2 bits a pixel, the first pixel in the lowest
/// bits. BC6H has the first 32 only.
const TWO_SUBSETS: [u32; 64] = [
    0x50505050, 0x40404040, 0x54545454, 0x54505040, 0x50404000, 0x55545450, 0x55545040, 0x54504000, 0x50400000,
    0x55555450, 0x55544000, 0x54400000, 0x55555440, 0x55550000, 0x55555500, 0x55000000, 0x55150100, 0x00004054,
    0x15010000, 0x00405054, 0x00004050, 0x15050100, 0x05010000, 0x40505054, 0x00404050, 0x05010100, 0x14141414,
    0x05141450, 0x01155440, 0x00555500, 0x15014054, 0x05414150, 0x44444444, 0x55005500, 0x11441144, 0x05055050,
    0x05500550, 0x11114444, 0x41144114, 0x44111144, 0x15055054, 0x01055040, 0x05041050, 0x05455150, 0x14414114,
    0x50050550, 0x41411414, 0x00141400, 0x00041504, 0x00105410, 0x10541000, 0x04150400, 0x50410514, 0x41051450,
    0x05415014, 0x14054150, 0x41050514, 0x41505014, 0x40011554, 0x54150140, 0x50505500, 0x00555050, 0x15151010,
    0x54540404,
];

/// The same for the 64 ways to divide a block in three.
const THREE_SUBSETS: [u32; 64] = [
    0xAA685050, 0x6A5A5040, 0x5A5A4200, 0x5450A0A8, 0xA5A50000, 0xA0A05050, 0x5555A0A0, 0x5A5A5050, 0xAA550000,
    0xAA555500, 0xAAAA5500, 0x90909090, 0x94949494, 0xA4A4A4A4, 0xA9A59450, 0x2A0A4250, 0xA5945040, 0x0A425054,
    0xA5A5A500, 0x55A0A0A0, 0xA8A85454, 0x6A6A4040, 0xA4A45000, 0x1A1A0500, 0x0050A4A4, 0xAAA59090, 0x14696914,
    0x69691400, 0xA08585A0, 0xAA821414, 0x50A4A450, 0x6A5A0200, 0xA9A58000, 0x5090A0A8, 0xA8A09050, 0x24242424,
    0x00AA5500, 0x24924924, 0x24499224, 0x50A50A50, 0x500AA550, 0xAAAA4444, 0x66660000, 0xA5A0A5A0, 0x50A050A0,
    0x69286928, 0x44AAAA44, 0x66666600, 0xAA444444, 0x54A854A8, 0x95809580, 0x96969600, 0xA85454A8, 0x80959580,
    0xAA141414, 0x96960000, 0xAAAA1414, 0xA05050A0, 0xA0A5A5A0, 0x96000000, 0x40804080, 0xA9A8A9A8, 0xAAAAAA44,
    0x2A4A5254,
];

/// The pixels whose index has a bit less, a bit for each pixel. Every subset has one: the first pixel of the block for
/// the first, and for the others as given by the format.
const TWO_ANCHORS: [u16; 64] = [
    0x8001, 0x8001, 0x8001, 0x8001, 0x8001, 0x8001, 0x8001, 0x8001, 0x8001, 0x8001, 0x8001, 0x8001, 0x8001, 0x8001,
    0x8001, 0x8001, 0x8001, 0x0005, 0x0101, 0x0005, 0x0005, 0x0101, 0x0101, 0x8001, 0x0005, 0x0101, 0x0005, 0x0005,
    0x0101, 0x0101, 0x0005, 0x0005, 0x8001, 0x8001, 0x0041, 0x0101, 0x0005, 0x0101, 0x8001, 0x8001, 0x0005, 0x0101,
    0x0005, 0x0005, 0x0005, 0x8001, 0x8001, 0x0041, 0x0041, 0x0005, 0x0041, 0x0101, 0x8001, 0x8001, 0x0005, 0x0005,
    0x8001, 0x8001, 0x8001, 0x8001, 0x8001, 0x0005, 0x0005, 0x8001,
];

/// The same for three subsets.
const THREE_ANCHORS: [u16; 64] = [
    0x8009, 0x0109, 0x8101, 0x8009, 0x8101, 0x8009, 0x8009, 0x8101, 0x8101, 0x8101, 0x8041, 0x8041, 0x8041, 0x8021,
    0x8009, 0x0109, 0x8009, 0x0109, 0x8101, 0x8009, 0x8009, 0x0109, 0x8041, 0x0501, 0x0029, 0x8101, 0x0141, 0x0441,
    0x8101, 0x8021, 0x8401, 0x8101, 0x8101, 0x8009, 0x8009, 0x0421, 0x0441, 0x0501, 0x0301, 0x8401, 0x8041, 0x8009,
    0x8101, 0x8021, 0x8009, 0x8041, 0x8041, 0x8101, 0x8009, 0x8009, 0x8021, 0x8021, 0x8021, 0x8101, 0x8021, 0x8401,
    0x8021, 0x8401, 0x8101, 0xA001, 0x8009, 0x9001, 0x8009, 0x0109,
];

/// How a block is divided into subsets.
#[derive(Clone, Copy)]
pub(super) struct Partition {
    subsets: u32,
    anchors: u16,
}

impl Partition {
    /// The way with the given number of all those with 1, 2 or 3 subsets.
    pub(super) fn new(subsets: usize, shape: usize) -> Self {
        match subsets {
            1 => Self { subsets: 0, anchors: 1 },
            2 => Self { subsets: TWO_SUBSETS[shape], anchors: TWO_ANCHORS[shape] },
            _ => Self { subsets: THREE_SUBSETS[shape], anchors: THREE_ANCHORS[shape] },
        }
    }

    /// The subset a pixel belongs to.
    #[inline(always)]
    pub(super) fn subset(self, pixel: usize) -> usize {
        (self.subsets >> (2 * pixel) & 3) as usize
    }

    /// The pixel of a subset whose index has a bit less.
    pub(super) fn anchor(self, subset: usize) -> usize {
        (0..16).find(|pixel| self.is_anchor(*pixel) == 1 && self.subset(*pixel) == subset).unwrap_or(0)
    }

    /// 1 if the pixel's index has a bit less than the others, because its highest one is always 0.
    #[inline(always)]
    pub(super) fn is_anchor(self, pixel: usize) -> u32 {
        u32::from(self.anchors >> pixel & 1)
    }
}

/// The weight of the second endpoint, of 64, for each index of 2, 3 or 4 bits.
pub(super) fn steps(index_bits: u32) -> &'static [u8] {
    match index_bits {
        2 => &[0, 21, 43, 64],
        3 => &[0, 9, 18, 27, 37, 46, 55, 64],
        _ => &[0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64],
    }
}

/// Reads a block from its lowest bit on.
pub(super) struct BitReader(u128);

impl BitReader {
    pub(super) fn new(block: &[u8; 16]) -> Self {
        Self(u128::from_le_bytes(*block))
    }

    /// The next bits, at most 32. After the end of the block they are 0.
    #[inline(always)]
    pub(super) fn take(&mut self, count: u32) -> u32 {
        let value = self.0 as u32 & ((1u64 << count) - 1) as u32;
        self.0 >>= count;
        value
    }
}

/// Writes a block from its lowest bit on.
#[derive(Default)]
pub(super) struct BitWriter {
    bits: u128,
    position: u32,
}

impl BitWriter {
    /// Appends the lowest bits of a value.
    pub(super) fn put(&mut self, value: u32, count: u32) {
        self.bits |= u128::from(value & ((1u64 << count) - 1) as u32) << self.position;
        self.position += count;
    }

    pub(super) fn finish(self) -> [u8; 16] {
        debug_assert_eq!(self.position, 128);
        self.bits.to_le_bytes()
    }
}
