//! Compares with fixtures written by the C# library (tauri/parity).

use sb_gfx::{Gfx, Matrix, Tag, TagBody};
use sb_io::SoulsFile;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn movie_names() -> Vec<String> {
    let files = std::fs::read_dir(path("")).unwrap().map(|file| file.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<_> = files.filter_map(|file| file.strip_suffix(".bin").map(String::from)).collect();
    names.sort();
    names
}

/// Lists the differences between two JSON values. Floats are compared by their bits, with the 32 that C# has.
fn compare(expected: &Value, actual: &Value, path: &str, differences: &mut Vec<String>) {
    match (expected, actual) {
        (Value::Object(expected), Value::Object(actual)) if expected.len() == actual.len() => {
            for (key, value) in expected {
                match actual.get(key) {
                    Some(actual) => compare(value, actual, &format!("{path}.{key}"), differences),
                    None => differences.push(format!("{path}.{key} is missing")),
                }
            }
        }
        (Value::Array(expected), Value::Array(actual)) if expected.len() == actual.len() => {
            for (i, (expected, actual)) in expected.iter().zip(actual).enumerate() {
                compare(expected, actual, &format!("{path}[{i}]"), differences);
            }
        }
        (Value::Number(a), Value::Number(b)) if a.is_f64() || b.is_f64() => {
            if a.as_f64().map(|v| (v as f32).to_bits()) != b.as_f64().map(|v| (v as f32).to_bits()) {
                differences.push(format!("{path}: {a} in C#, {b} here"));
            }
        }
        // The rest of the message is .NET's own
        (Value::String(a), Value::String(b)) if path.contains(".typed_fallbacks[") && a.contains("(Parameter '") => {
            if a.split(':').next() != b.split(':').next() {
                differences.push(format!("{path}: {a} in C#, {b} here"));
            }
        }
        _ if expected != actual => differences.push(format!("{path}: {expected} in C#, {actual} here")),
        _ => (),
    }
}

fn assert_same(name: &str, expected: &Value, actual: &Value) {
    let mut differences = Vec::new();
    compare(expected, actual, "", &mut differences);
    assert!(
        differences.is_empty(),
        "{name}: {} differ: {:#?}",
        differences.len(),
        &differences[..differences.len().min(20)]
    );
}

fn assert_bytes(name: &str, expected: &[u8], actual: &[u8]) {
    if expected != actual {
        let first = expected.iter().zip(actual).position(|(a, b)| a != b);
        panic!("{name}: {} bytes in C#, {} here; first difference at {first:X?}", expected.len(), actual.len());
    }
}

/// What C# works out from the values.
fn extra(movie: &Gfx) -> Value {
    let tags: Vec<&Tag> = movie.all_tags().collect();
    let index = |tag: &Tag| tags.iter().position(|&other| std::ptr::eq(other, tag));
    let characters: Vec<_> = movie.characters().iter().map(|(&id, &tag)| json!([id, index(tag)])).collect();
    let shapes = tags.iter().filter(|tag| matches!(tag.body, TagBody::DefineShape(_)));
    let matrices = tags.iter().filter_map(|tag| match &tag.body {
        TagBody::PlaceObject(place) => place.matrix.map(|matrix| matrix.to_matrix3x2()),
        _ => None,
    });
    json!({
        "compressed": movie.is_compressed(),
        "frames": movie.frames_per_second(),
        "width": movie.frame_size.width(),
        "height": movie.frame_size.height(),
        "names": tags.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "characters": characters,
        "fills": shapes
            .map(|tag| tag.first_fill().map(|fill| json!({ "fill": fill, "repeats": fill.repeats() })))
            .collect::<Vec<_>>(),
        "matrices": matrices.collect::<Vec<_>>(),
    })
}

#[test]
fn movies_match() {
    let names = movie_names();
    for name in &names {
        let data = fixture(&format!("{name}.bin"));
        let expected: Value = serde_json::from_slice(&fixture(&format!("{name}.json"))).unwrap();
        let movie = Gfx::from_bytes(&data).unwrap_or_else(|e| panic!("{name}: {e}"));

        // Without those that are nested too deeply for JSON
        if !expected["value"].is_null() {
            let value = serde_json::to_value(&movie).unwrap();
            assert_same(name, &expected["value"], &value);
            assert_eq!(serde_json::from_value::<Gfx>(value).unwrap(), movie, "{name}");
        }
        assert_same(name, &expected["extra"], &extra(&movie));
        assert_eq!(Gfx::is(&data), expected["matches"], "{name}");

        let written = path(&format!("{name}.written"));
        let written = if written.exists() { std::fs::read(written).unwrap() } else { data };
        assert_bytes(name, &written, &movie.to_bytes().unwrap());
    }
    assert!(names.len() > 40, "only {} movies", names.len());
}

fn count_tags(tags: &[Tag]) -> i32 {
    let nested = |tag: &Tag| if let TagBody::DefineSprite(sprite) = &tag.body { count_tags(&sprite.tags) } else { 0 };
    tags.iter().map(|tag| 1 + nested(tag)).sum()
}

/// The changes the generator makes.
fn edit(tags: &mut [Tag], n: &mut i32) {
    for tag in tags {
        *n += 1;
        let n_float = *n as f32;
        let n_now = *n;
        tag.long_header = n_now % 5 == 0;
        match &mut tag.body {
            TagBody::PlaceObject(place) => {
                if n_now % 2 == 0 {
                    let matrix = place.matrix.get_or_insert_default();
                    (matrix.scale_bits, matrix.rotate_bits, matrix.translate_bits) = (0, 0, 0);
                }
                if let Some(matrix) = &mut place.matrix {
                    matrix.translate(n_now * 1000, n_now * -777);
                    if n_now % 3 == 0 {
                        let position = [n_float * 1.025, n_float * -3.3];
                        matrix.set_matrix3x2([n_float / 7.0, n_float / -9.0, 0.0, 1.0, position[0], position[1]]);
                    }
                }
                if let Some(transform) = &mut place.color_transform {
                    transform.bits = n_now as u32 % 4;
                    transform.has_add = n_now % 3 != 0;
                    transform.red_add = n_now % 256;
                }
                if n_now % 4 == 0 {
                    place.name = Some("Größe 大".into());
                }
            }
            TagBody::DefineEditText(text) => {
                text.bounds.bits = 0;
                text.initial_text = (n_now % 2 != 0).then(|| "x".into());
                text.font_id = None;
            }
            TagBody::DefineShape(shape) => shape.bounds.x_max += n_now * 100,
            TagBody::DefineExternalImage2(image) => image.file_name = "new.tga".into(),
            TagBody::DefineSprite(sprite) => edit(&mut sprite.tags, n),
            _ => {}
        }
    }
}

#[test]
fn edited_movies_match() {
    for name in movie_names() {
        let mut movie = Gfx::from_bytes(&fixture(&format!("{name}.bin"))).unwrap();
        movie.frame_size.bits = 0;
        let mut n = 0;
        edit(&mut movie.tags, &mut n);
        assert_eq!(n, count_tags(&movie.tags));
        assert_bytes(&name, &fixture(&format!("{name}.edited")), &movie.to_bytes().unwrap());
    }
}

#[test]
fn matrices_match() {
    #[derive(Deserialize)]
    struct Case {
        bits: [u32; 6],
        before: Matrix,
        after: Matrix,
        pixels: [u32; 6],
        translated: Matrix,
    }
    let cases: Vec<Case> = serde_json::from_slice(&fixture("matrices.json")).unwrap();
    for case in &cases {
        let input = case.bits.map(f32::from_bits);
        let mut matrix = case.before;
        matrix.set_matrix3x2(input);
        assert_eq!(matrix, case.after, "{input:?}");
        assert_eq!(matrix.to_matrix3x2().map(f32::to_bits), case.pixels, "{input:?}");
        matrix.translate(1 << 30, -5);
        assert_eq!(matrix, case.translated, "{input:?}");
    }
    assert_eq!(cases.len(), 100);
}

fn from_hex(hex: &str) -> Vec<u8> {
    (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap()).collect()
}

#[test]
fn set_bytes_match() {
    #[derive(Deserialize)]
    struct Case {
        movie: String,
        index: usize,
        data: String,
        readable: bool,
        after: Option<String>,
    }
    let cases: Vec<Case> = serde_json::from_slice(&fixture("set_bytes.json")).unwrap();
    for (i, case) in cases.iter().enumerate() {
        let mut movie = Gfx::from_bytes(&fixture(&format!("{}.bin", case.movie))).unwrap();
        let tag = &mut movie.tags[case.index];
        let before = tag.clone();
        let result = tag.set_bytes(&from_hex(&case.data));
        assert_eq!(result.is_ok(), case.readable, "{i}: {result:?}");
        if !case.readable {
            assert_eq!(*tag, before, "{i}");
        }
        match &case.after {
            Some(after) => assert_bytes(&format!("{i}"), &from_hex(after), &tag.to_bytes().unwrap()),
            None => assert!(!case.readable || tag.to_bytes().is_err(), "{i}"),
        }
    }
    assert!(cases.len() > 200);
}

#[test]
fn large_movies_compress_the_same() {
    let data = fixture("large.cfx");
    let mut movie = Gfx::from_bytes(&data).unwrap();
    assert_bytes("large.cfx", &data, &movie.to_bytes().unwrap());
    movie.signature = "GFX".into();
    assert!(movie.to_bytes().unwrap().len() > 300_000);
}

#[test]
fn sizes_of_a_movie_match() {
    let expected: Vec<bool> = serde_json::from_slice(&fixture("matches.json")).unwrap();
    let mut data = b"GFX\x0B".to_vec();
    data.resize(expected.len(), 0);
    let actual: Vec<_> = (0..expected.len()).map(|length| Gfx::is(&data[..length])).collect();
    assert_eq!(actual, expected);
}

/// C# has the same in `ToMatrix3x2`: terms that aren't stored don't count.
#[test]
fn unstored_terms_are_the_identity() {
    let matrix =
        Matrix { scale_x: 5, scale_y: 6, rotate_skew0: 7, rotate_skew1: 8, translate_x: 20, ..Matrix::default() };
    assert_eq!(matrix.to_matrix3x2(), [1.0, 0.0, 0.0, 1.0, 1.0, 0.0]);
}
