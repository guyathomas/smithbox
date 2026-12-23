//! Compares the textures of the Xbox 360, PS5 and Switch 2, and decoded ASTC blocks, with what the C# library makes of
//! the same data (tauri/parity).

use sb_assets::tpf::{decode_astc, AstcFormat, DxgiFormat, Platform, TexHeader, TexType, Texture};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::PathBuf;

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

fn fixture(name: &str) -> String {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", "console_textures", name].iter().collect();
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// SplitMix64, as in the C# generator.
fn noise(seed: u64, length: usize) -> Vec<u8> {
    let mut state = seed;
    let next = || {
        state = state.wrapping_add(0x9E3779B97F4A7C15);
        let z = (state ^ (state >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    };
    let mut bytes: Vec<u8> = std::iter::repeat_with(next).take(length.div_ceil(8)).flat_map(u64::to_le_bytes).collect();
    bytes.truncate(length);
    bytes
}

/// FNV-1a.
fn hash(data: &[u8]) -> String {
    let hash = data.iter().fold(0xCBF29CE484222325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100000001B3));
    format!("{hash:016x}")
}

fn assert_same(wrong: &[String]) {
    assert!(wrong.is_empty(), "{} differ:\n{}", wrong.len(), wrong[..wrong.len().min(30)].join("\n"));
}

/// Compares each texture of a file, and returns how many C# makes something of, by platform.
fn check_textures(name: &str) -> [usize; 11] {
    let data = noise(1, 0x40000);
    let mut wrong = Vec::new();
    let mut succeeded = [0; 11];
    for line in fixture(name).lines() {
        let split = line.match_indices(' ').nth(9).unwrap().0;
        let (input, expected) = (&line[..split], &line[split + 1..]);
        let numbers: Vec<i32> = input.split(' ').map(|n| n.parse().unwrap()).collect();
        let [platform, format, dxgi_format, r#type, width, height, mipmaps, texture_count, unk2, length] =
            numbers[..].try_into().unwrap();
        let texture = Texture {
            platform: (platform as u8).try_into().unwrap(),
            format: format as u8,
            r#type: (r#type as u8).try_into().unwrap(),
            mipmaps: mipmaps as u8,
            bytes: data[..length as usize].into(),
            header: Some(TexHeader {
                width: width as i16,
                height: height as i16,
                texture_count,
                unk2,
                dxgi_format,
                ..TexHeader::default()
            }),
            ..Texture::default()
        };
        succeeded[platform as usize] += usize::from(expected != "error");
        let actual = match texture.headerize() {
            Ok(dds) => format!("{} {}", dds.len(), hash(&dds)),
            Err(_) => "error".to_owned(),
        };
        if actual != expected {
            wrong.push(format!("{input}: {expected} in C#, {actual} here"));
        }
    }
    assert_same(&wrong);
    succeeded
}

#[test]
fn console_textures_match() {
    let [_, xbox360, .., ps5, _, switch2] = check_textures("headerize.txt");
    assert!(xbox360 > 300 && ps5 > 300 && switch2 > 500, "{xbox360} {ps5} {switch2}");
}

/// Nothing that C# opens may fail, whatever it is.
#[test]
fn odd_textures_of_every_platform_match() {
    let succeeded = check_textures("every_platform.txt");
    assert!([0, 1, 2, 4, 8, 10].iter().all(|&platform| succeeded[platform] > 30), "{succeeded:?}");
}

/// Every block mode with each number of partitions.
fn mode_blocks(seed: u64) -> Vec<u8> {
    let mut blocks = noise(seed, 0x2000 * 16);
    for (i, block) in blocks.as_chunks_mut::<16>().0.iter_mut().enumerate() {
        block[0] = i as u8;
        block[1] = block[1] & 0xE0 | (i >> 8) as u8;
    }
    blocks
}

/// Blocks most of which are well-formed, unlike random ones.
fn valid_blocks(seed: u64) -> Vec<u8> {
    const ENDPOINT_MODES: [u32; 10] = [0, 1, 4, 5, 6, 8, 9, 10, 12, 13];
    let mut blocks = noise(seed, 0x1000 * 16);
    for (i, block) in (0u32..).zip(blocks.as_chunks_mut::<16>().0) {
        let mut start = u32::from_le_bytes(block[..4].try_into().unwrap());
        let mut mode = start & 0x4B0 | 0x42;
        let partitions = i % 4;
        if partitions == 3 {
            mode &= !0x400;
        }
        start = start & 0xFFFFE000 | mode | partitions << 11;
        start = match partitions {
            0 => start & !0x1E000 | ENDPOINT_MODES[i as usize / 4 % 10] << 13,
            _ => start & !0x1F800000 | (i / 4 % 2) << 25,
        };
        block[..4].copy_from_slice(&start.to_le_bytes());
    }
    blocks
}

fn constant_blocks(is_hdr: bool) -> Vec<u8> {
    let start: u64 = if is_hdr { 0xFFFFFFFFFFFFFFFC } else { 0xFFFFFFFFFFFFFDFC };
    let block = |i: u16| {
        let colors = (0..4).flat_map(move |c| (i * 4 + c).to_le_bytes());
        start.to_le_bytes().into_iter().chain(colors)
    };
    (0..0x4000).flat_map(block).collect()
}

#[test]
fn astc_blocks_match() {
    const BLOCKS_PER_ROW: usize = 64;
    let mut wrong = Vec::new();
    let mut formats = 0;
    for line in fixture("astc.txt").lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let [kind, dxgi_format, seed, trim_x, trim_y, expected] = words[..].try_into().unwrap();
        let seed: u64 = seed.parse().unwrap();
        let blocks = match kind {
            "modes" => mode_blocks(seed),
            "valid" => valid_blocks(seed),
            _ => constant_blocks(seed == 0),
        };
        let format = AstcFormat::of(DxgiFormat(dxgi_format.parse().unwrap())).unwrap();
        let width = format.block_width * BLOCKS_PER_ROW - trim_x.parse::<usize>().unwrap();
        let height = format.block_height * (blocks.len() / 16 / BLOCKS_PER_ROW) - trim_y.parse::<usize>().unwrap();
        let image = decode_astc(&blocks, width, height, format).unwrap();
        if hash(&image) != expected {
            wrong.push(line.to_owned());
        }
        if kind == "valid" {
            formats += 1;
            // So that the comparison isn't one of errors
            let errors = image.as_chunks().0.iter().filter(|&texel| texel == &[0xFF, 0, 0xFF, 0xFF]).count();
            let most = if format.block_width == 4 || format.block_height == 4 { 80 } else { 40 };
            assert!(errors * 100 < image.len() / 4 * most, "{line}: {errors} of {} texels", image.len() / 4);
        }
    }
    assert_same(&wrong);
    assert_eq!(formats, 14 * 3);
}

#[test]
fn astc_formats_are_known() {
    let sizes: Vec<_> = (0..256).filter_map(|i| AstcFormat::of(DxgiFormat(i))).collect();
    assert_eq!(sizes.len(), 14 * 3);
    let of = |format| AstcFormat::of(DxgiFormat(format)).map(|f| (f.block_width, f.block_height, f.is_srgb));
    assert_eq!(of(134), Some((4, 4, false)));
    assert_eq!(of(159), Some((8, 6, true)));
    assert_eq!(of(187), Some((12, 12, true)));
    assert_eq!((of(132), of(136), of(188)), (None, None, None));
}

#[test]
fn astc_with_missing_blocks_ends_in_blank_texels() {
    let format = AstcFormat::of(DxgiFormat(134)).unwrap();
    let blocks = constant_blocks(false);
    // Two blocks of 0xC0 and a part of a third
    let image = decode_astc(&blocks[0x3000 * 16..][..40], 8, 8, format).unwrap();
    let (present, missing) = image.split_at(8 * 4 * 4);
    assert!(present.iter().all(|&b| b == 0xC0) && missing.iter().all(|&b| b == 0) && missing.len() == 8 * 4 * 4);
    assert!(decode_astc(&[], 0, 5, format).unwrap().is_empty());
    assert!(decode_astc(&blocks, usize::MAX, 2, format).is_err());
    assert!(decode_astc(&blocks, 0x8000, 0x8000, format).is_err());
}

#[test]
fn damaged_switch2_headers_fail() {
    let headerize = |header: TexHeader, length: usize| {
        let texture = Texture {
            platform: Platform::NintendoSwitch2,
            r#type: TexType::Texture,
            mipmaps: 1,
            bytes: vec![1; length].into(),
            header: Some(header),
            ..Texture::default()
        };
        texture.headerize()
    };
    let header = TexHeader { width: 64, height: 64, dxgi_format: 71, ..TexHeader::default() };
    assert!(headerize(header.clone(), 0x800).is_ok());
    // What is missing is left blank, unless there is too much of it
    assert!(headerize(header.clone(), 0x10).is_ok());
    let large = TexHeader { width: 0x4000, height: 0x4000, dxgi_format: 98, ..header.clone() };
    assert!(headerize(large.clone(), 0x10).is_ok());
    assert!(headerize(TexHeader { texture_count: 2, ..large }, 0x10).is_err());
    assert!(headerize(TexHeader { texture_count: i32::MAX, ..header.clone() }, 0x800).is_err());
    for unk2 in [-1, 23, i32::MAX, i32::MIN] {
        assert!(headerize(TexHeader { unk2, ..header.clone() }, 0x800).is_err());
    }
    for dxgi_format in [-1, 0, 66, 1000] {
        assert!(headerize(TexHeader { dxgi_format, ..header.clone() }, 0x800).is_err());
    }
}

#[test]
fn textures_of_negative_sizes_stay_small() {
    for platform in [Platform::Ps4, Platform::Ps5] {
        let headerize = |side: i16| {
            let header = TexHeader { width: side, height: side, dxgi_format: 28, ..TexHeader::default() };
            let bytes = vec![1; 0x1000].into();
            Texture { platform, mipmaps: 1, bytes, header: Some(header), ..Texture::default() }.headerize()
        };
        // C# makes a blank image of the first
        assert!(headerize(-16).is_ok());
        assert!(headerize(i16::MIN).is_err());
    }
}

#[test]
fn damaged_console_textures_fail_cleanly() {
    const PLATFORMS: [Platform; 6] =
        [Platform::Xbox360, Platform::Ps5, Platform::NintendoSwitch2, Platform::Pc, Platform::Ps3, Platform::Ps4];
    let data = noise(2, 0x8000);
    let numbers: Vec<u64> = noise(3, 8 * 12 * 6000).as_chunks().0.iter().map(|b| u64::from_le_bytes(*b)).collect();
    let mut succeeded = 0;
    for (i, numbers) in numbers.as_chunks::<12>().0.iter().enumerate() {
        // Sides and counts of any size, but mostly small ones, which get further
        let number = |n: usize| (numbers[n] >> 32 >> (numbers[n] % 32)) as i32;
        let length = numbers[0] as usize % data.len();
        let texture = Texture {
            platform: PLATFORMS[i % 6],
            format: numbers[1] as u8,
            r#type: (numbers[2] as u8 % 4).try_into().unwrap(),
            mipmaps: numbers[3] as u8 >> (numbers[4] % 8),
            bytes: data[..length].into(),
            header: Some(TexHeader {
                width: number(5) as i16,
                height: number(6) as i16,
                texture_count: number(7) >> 8,
                unk2: number(8) >> 28,
                dxgi_format: numbers[9] as i32 & 0xFF,
                ..TexHeader::default()
            }),
            ..Texture::default()
        };
        let before = IN_USE.get();
        PEAK.set(before);
        succeeded += usize::from(texture.headerize().is_ok());
        let used = (PEAK.get() - before) as usize;
        // A byte of ASTC is up to 36 of the result, which is copied once. On Switch 2 up to 256 MB may be blank, twice
        let least = if texture.platform == Platform::NintendoSwitch2 { 520 << 20 } else { 4 << 20 };
        assert!(used < least + 160 * length, "{i}: {used} bytes for {length}");
    }
    assert!(succeeded > 500, "{succeeded}");
}
