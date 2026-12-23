//! Files that are cut short or changed fail with an error, or give an image. They never panic or take much memory.

use crate::common::{Case, Topic};
use sb_assets::tpf::DxgiFormat;
use sb_texture::dds::{Metadata, Texture};
use sb_texture::{
    decode_dds, decode_image_file, encode, grow, patch, CellImage, CellPatch, EncodeRequest, EncodedTexture, Image,
};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

const MEMORY_BASE: usize = 1 << 16;
/// BC1 has 8 bytes for 16 pixels, which take 64 bytes when they are decoded.
const MEMORY_FACTOR: usize = 12;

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

// SAFETY: only passes on to the system allocator, and the counters don't allocate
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

/// Checks what follows from an edit that worked: the file is as good as before.
fn check(result: Result<EncodedTexture, sb_texture::TextureError>) {
    if let Ok(texture) = result {
        let metadata = Metadata::read_dds(&texture.dds).unwrap();
        assert_eq!((metadata.width, metadata.height), (texture.width, texture.height));
        assert_eq!((metadata.format, metadata.mip_levels), (texture.format, texture.mip_levels));
        Texture::read_dds(&texture.dds).unwrap();
    }
}

/// Runs everything that takes a DDS file.
pub fn exercise(file: &[u8]) {
    let before = IN_USE.get();
    PEAK.set(before);
    let _ = decode_dds(file);
    let used = (PEAK.get() - before) as usize;
    assert!(used <= MEMORY_BASE + MEMORY_FACTOR * file.len(), "{used} bytes for a file of {}", file.len());

    let image = CellImage::Pixels(Image::rgba8(3, 2, vec![90; 24]).unwrap());
    check(patch(file, &[CellPatch { name: "cell".into(), x: -1, y: 2, width: 9, height: 7, image }]));
    check(grow(file, 40, 40));
    for format in [71, 87] {
        check(encode(file, ".dds", &EncodeRequest { format: DxgiFormat(format), ..Default::default() }));
    }
}

/// Changes each number of the header, and cuts the file off in several places.
pub fn damage(file: &[u8], header: usize, mut run: impl FnMut(&[u8])) {
    for offset in (0..file.len().min(header).saturating_sub(3)).step_by(4) {
        for value in [0, 1, 7, 16384, 0x7FFF_FFFF, u32::MAX] {
            let mut changed = file.to_vec();
            changed[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            run(&changed);
        }
    }
    for length in (0..header.min(file.len())).step_by(9).chain((0..4).map(|i| file.len() * i / 4)) {
        run(&file[..length]);
    }
}

#[test]
fn damaged_dds_files_do_no_harm() {
    let (decoded, read) = (Topic::open("decode"), Topic::open("read"));
    let decoded = decoded.cases().map(|case| case.blob(0).to_vec()).enumerate();
    let is_large = |file: &[u8]| Metadata::read_dds(file).is_ok_and(|metadata| (94..=99).contains(&metadata.format.0));
    let files = decoded.filter(|(i, file)| i % 8 == 0 || is_large(file)).map(|(_, file)| file);
    let mut readable = 0;
    for file in files.chain(read.cases().map(|case| case.blob(0).to_vec()).step_by(15)) {
        damage(&file, 148, |changed| {
            readable += usize::from(Texture::read_dds(changed).is_ok());
            exercise(changed);
        });
    }
    assert!(readable > 1000, "only {readable} files could be read");
}

#[test]
fn damaged_image_files_do_no_harm() {
    let topic = Topic::open("images");
    let is_file = |case: &Case| case.words[0] == "read";
    for case in topic.cases().filter(is_file).step_by(2) {
        damage(case.blob(2), 80, |changed| {
            if let Ok(image) = decode_image_file(changed) {
                assert_eq!(image.pixels().len(), image.width() * image.height() * 4);
            }
        });
    }
}
