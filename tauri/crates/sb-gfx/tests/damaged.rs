//! Movies that are cut short or damaged fail with an error, or keep what is damaged as it is.

use sb_gfx::{FilterType, Gfx, PlaceObject, Tag, TagBody, TagCode};
use sb_io::SoulsFile;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::PathBuf;

const MEMORY_BASE: usize = 1 << 20;
const MEMORY_FACTOR: usize = 64;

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

fn fixtures() -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures"].iter().collect()
}

/// Checks that reading and using the data takes no more memory than the size allows for.
fn exercise(data: &[u8], size: usize, what: &str) {
    let before = IN_USE.get();
    PEAK.set(before);
    if let Ok(movie) = Gfx::from_bytes(data) {
        movie.characters();
        for tag in movie.all_tags() {
            tag.first_fill();
            let _ = tag.to_string();
        }
        // What could be read can be written, and gives the same when read again
        let written = movie.to_bytes().unwrap();
        assert_eq!(Gfx::from_bytes(&written).unwrap().tags, movie.tags, "{what}");
    }
    let used = (PEAK.get() - before) as usize;
    assert!(used <= MEMORY_BASE + MEMORY_FACTOR * size, "{what} takes {used} bytes");
}

/// Makes the same changes as the C# generator, and compares what comes of them.
#[test]
fn damaged_movies_match() {
    let list = std::fs::read_to_string(fixtures().join("damaged.txt")).unwrap();
    let (mut name, mut data) = ("", Vec::new());
    let (mut count, mut readable) = (0, 0);
    let mut wrong = Vec::new();
    for line in list.lines() {
        if let Some(next) = line.strip_prefix('>') {
            name = next;
            data = std::fs::read(fixtures().join(format!("{name}.bin"))).unwrap();
            continue;
        }
        let words: Vec<&str> = line.splitn(3, ' ').collect();
        let position = usize::from_str_radix(words[0], 16).unwrap();
        let mut damaged = data.clone();
        if words[1] == "cut" {
            damaged.truncate(position);
        } else {
            damaged[position] = u8::from_str_radix(words[1], 16).unwrap();
        }
        let (actual, error) = match Gfx::from_bytes(&damaged) {
            Err(e) => ("unreadable".to_owned(), e.to_string()),
            Ok(movie) => {
                let written = movie.to_bytes().unwrap();
                let hash = written.iter().fold(2166136261u32, |h, &b| (h ^ u32::from(b)).wrapping_mul(16777619));
                (format!("{hash:08X} {}", movie.typed_fallbacks.len()), String::new())
            }
        };
        count += 1;
        readable += usize::from(error.is_empty());
        if actual != words[2] {
            wrong.push(format!("{name} {line}: {actual} {error}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {count} differ:\n{}", wrong.len(), wrong.join("\n"));
    assert!(readable > 1500, "only {readable} of {count} could be read");
}

#[test]
fn damaged_movies_fail_cleanly() {
    // Xorshift, so every run makes the same changes
    let mut state = 0x9E3779B97F4A7C15u64;
    let mut random = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 16) as usize % below
    };

    let mut paths: Vec<_> = std::fs::read_dir(fixtures()).unwrap().map(|f| f.unwrap().path()).collect();
    paths.sort();
    paths.retain(|path| path.extension().is_some_and(|e| e == "bin"));
    assert!(paths.len() > 40);
    for path in paths {
        let data = std::fs::read(&path).unwrap();
        for i in 0..200 {
            let mut damaged = data.clone();
            if i % 4 == 0 {
                damaged.truncate(random(data.len()));
            } else {
                for _ in 0..=random(4) {
                    let place = random(data.len());
                    match random(3) {
                        0 => damaged[place] ^= 1 << random(8),
                        1 => damaged[place] = random(256) as u8,
                        _ => {
                            let value: u32 = [0, 1, 0x7FFFFFFF, 0xFFFFFFFF, 0x80000000, 0xFFFFFF, 0x3F][random(7)];
                            let end = (place + 4).min(data.len());
                            damaged[place..end].copy_from_slice(&value.to_le_bytes()[..end - place]);
                        }
                    }
                }
            }
            // A compressed movie can be much smaller than what is in it
            exercise(&damaged, data.len().max(0x1000), &format!("{} change {i}", path.display()));
        }
    }
}

fn raw(code: TagCode, data: &[u8]) -> Tag {
    Tag::new(code, TagBody::Raw(data.to_vec()))
}

/// C# runs out of stack.
#[test]
fn sprites_in_sprites_end_somewhere() {
    let mut data = Vec::new();
    for _ in 0..20_000 {
        let mut outer = vec![0xFF, 0x09];
        outer.extend((data.len() as u32 + 4).to_le_bytes());
        outer.extend([1, 0, 1, 0]);
        // Built back to front, as the length of the inner one comes first
        outer.reverse();
        data.extend(outer);
    }
    data.reverse();
    let movie = Gfx { tags: vec![raw(TagCode(0x3FF), &[])], ..Gfx::default() };
    let mut file = movie.to_bytes().unwrap();
    file.truncate(file.len() - 2);
    file.extend(data);
    let length = file.len() as u32;
    file[4..8].copy_from_slice(&length.to_le_bytes());

    exercise(&file, file.len(), "nested sprites");
    let movie = Gfx::from_bytes(&file).unwrap();
    assert_eq!(movie.all_tags().count(), 65);
    assert_eq!(movie.typed_fallbacks, ["DefineSprite: The sprite is nested too deeply."]);
    assert!(movie.to_bytes().unwrap() == file);
}

#[test]
fn small_tags_take_little_memory() {
    for tag in [[0x40, 0], [0x80, 6], [0, 7], [0xC0, 0x0A]] {
        let mut file = Gfx::default().to_bytes().unwrap();
        file.extend(tag.repeat(500_000));
        let length = file.len() as u32;
        file[4..8].copy_from_slice(&length.to_le_bytes());
        // Each of these leaves a message about why it can't be read
        exercise(&file, file.len() * if tag == [0x40, 0] { 1 } else { 4 }, &format!("{tag:?}"));
    }
}

#[test]
fn what_does_not_fit_fails() {
    let write = |tag: Tag| Gfx { tags: vec![tag], ..Gfx::default() }.to_bytes();
    let place = |change: fn(&mut PlaceObject)| {
        let mut place = PlaceObject::default();
        change(&mut place);
        write(Tag::new(TagCode::PLACE_OBJECT3, TagBody::PlaceObject(Box::new(place))))
    };
    place(|p| p.matrix.get_or_insert_default().translate(0x3FFF_FFFF, 0)).unwrap();
    assert!(place(|p| p.matrix.get_or_insert_default().translate(0x4000_0000, 0)).is_err());
    assert!(place(|p| p.color_transform.get_or_insert_default().bits = 16).is_err());
    let filter = sb_gfx::Filter { r#type: FilterType::Blur, data: vec![0; 9] };
    let mut many = PlaceObject { filters: Some(vec![filter; 256]), ..PlaceObject::default() };
    let tag = |place: &PlaceObject| Tag::new(TagCode::PLACE_OBJECT3, TagBody::PlaceObject(Box::new(place.clone())));
    assert!(write(tag(&many)).is_err());
    many.filters.as_mut().unwrap().pop();
    write(tag(&many)).unwrap();

    let filter = |r#type, data: &[u8]| {
        let filter = sb_gfx::Filter { r#type, data: data.to_vec() };
        write(tag(&PlaceObject { filters: Some(vec![filter]), ..PlaceObject::default() }))
    };
    filter(FilterType::GradientGlow, &[[1].as_slice(), &[0; 24]].concat()).unwrap();
    assert!(filter(FilterType::GradientGlow, &[[2].as_slice(), &[0; 24]].concat()).is_err());
    filter(FilterType::Convolution, &[[1, 2].as_slice(), &[0; 21]].concat()).unwrap();
    assert!(filter(FilterType::Convolution, &[1]).is_err());
    assert!(filter(FilterType::Blur, &[]).is_err());
    assert!(filter(FilterType::Blur, &[0; 10]).is_err());

    // The rest of the text would be read as other fields
    assert!(place(|p| p.name = Some("a\0b".into())).is_err());
    assert!(place(|p| p.class_name = Some("a\0".into())).is_err());
    let label = |name: &str| {
        let label = sb_gfx::FrameLabel { name: name.into(), ..Default::default() };
        write(Tag::new(TagCode::FRAME_LABEL, TagBody::FrameLabel(Box::new(label))))
    };
    label("a").unwrap();
    assert!(label("a\0").is_err());
    let text = sb_gfx::DefineEditText { initial_text: Some("a\0b".into()), ..Default::default() };
    assert!(write(Tag::new(TagCode::DEFINE_EDIT_TEXT, TagBody::DefineEditText(Box::new(text)))).is_err());

    let image = |name: &str| {
        let image = sb_gfx::DefineExternalImage2 { file_name: name.into(), ..Default::default() };
        write(Tag::new(TagCode::GFX_DEFINE_EXTERNAL_IMAGE2, TagBody::DefineExternalImage2(Box::new(image))))
    };
    image(&"a".repeat(255)).unwrap();
    assert!(image(&"a".repeat(256)).is_err());

    let shape = |code| write(Tag::new(code, TagBody::DefineShape(Box::default())));
    shape(TagCode::DEFINE_SHAPE3).unwrap();
    assert!(shape(TagCode::DEFINE_SHAPE4).is_err());

    write(raw(TagCode(0x3FF), &[])).unwrap();
    assert!(write(raw(TagCode(0x400), &[])).is_err());
    assert!(Gfx { signature: "GF".into(), ..Gfx::default() }.to_bytes().is_err());

    let mut sprite = Tag::new(TagCode::DEFINE_SPRITE, TagBody::DefineSprite(Box::default()));
    assert!(sprite.set_bytes(&[1, 0, 1, 0]).is_err());
}
