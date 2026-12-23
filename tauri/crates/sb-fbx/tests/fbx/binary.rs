//! Binary files: read, compare with the nodes that C# reads, write, compare the bytes.

use crate::common::{assert_same_text, bytes, hash, text, Rng};
use crate::dump;
use sb_fbx::{FbxDocument, FbxNode, FbxProperty, FbxValue};

const FILES: [&str; 11] = [
    "types",
    "types_wide",
    "bodies",
    "bodies_wide",
    "empty",
    "deep",
    "bad_text",
    "unusual_markers",
    "footer",
    "short_footer",
    "no_footer",
];

fn read(name: &str) -> FbxDocument {
    FbxDocument::from_bytes(&bytes(&format!("binary/{name}.fbx"))).unwrap()
}

#[test]
fn files_have_the_same_nodes() {
    for name in FILES {
        assert_same_text(name, &dump::document(&read(name)), &text(&format!("binary/{name}.txt")));
    }
}

#[test]
fn files_are_written_as_they_were() {
    for name in ["types", "types_wide", "bodies", "bodies_wide", "empty", "deep", "footer"] {
        assert!(read(name).to_bytes().unwrap() == bytes(&format!("binary/{name}.fbx")), "{name}");
    }
}

fn forget_compression(node: &mut FbxNode) {
    node.properties.iter_mut().for_each(|p| p.compressed = None);
    node.children.iter_mut().for_each(forget_compression);
}

/// Other versions, compression left to the writer, and every length of the footer's padding.
#[test]
fn written_bytes_are_the_same() {
    let expected = text("binary/written.txt");
    for line in expected.lines() {
        let [name, version, compression, expected] = line.split(' ').collect::<Vec<_>>()[..] else { panic!("{line}") };
        let mut version: i32 = version.parse().unwrap();
        let mut document = if name == "padding" {
            let text = "x".repeat(version as usize);
            version = 7400;
            FbxDocument { nodes: vec![FbxNode::new("N").with(text)], ..FbxDocument::default() }
        } else {
            read(name)
        };
        if compression == "chosen" {
            document.nodes.iter_mut().for_each(forget_compression);
        }
        assert_eq!(hash(&document.to_bytes_as(version).unwrap()), expected, "{line}");
    }
}

#[test]
fn arrays_are_compressed_to_the_same_bytes() {
    for line in text("binary/compressed.txt").lines() {
        let [kind, count, length, expected] = line.split(' ').collect::<Vec<_>>()[..] else { panic!("{line}") };
        let count: usize = count.parse().unwrap();
        let mut rng = Rng(count as u64);
        let mut value = |i: i32| match kind {
            "same" => 7,
            "squares" => i.wrapping_mul(i),
            "noise" => rng.next() as i32,
            "bits" => rng.below(4) as i32,
            _ => (((i % 97 - 48) * (i % 13)) as f32 / 64.0).to_bits() as i32,
        };
        let values: Vec<i32> = (0..count as i32).map(&mut value).collect();
        let document = FbxDocument { nodes: vec![FbxNode::new("Array").with(values)], ..FbxDocument::default() };
        let written = document.to_bytes().unwrap();
        assert_eq!((written.len().to_string(), hash(&written)), (length.to_owned(), expected.to_owned()), "{line}");
        assert_eq!(FbxDocument::from_bytes(&written).unwrap().nodes, document.nodes, "{line}");
    }
}

/// C# ends the program for files that are nested deeper than its stack, here they are an error.
#[test]
fn nesting_is_limited() {
    let nested = |levels: usize| {
        let node =
            (1..levels).fold(FbxNode::new("A"), |child, _| FbxNode { children: vec![child], ..FbxNode::new("A") });
        FbxDocument { nodes: vec![node], ..FbxDocument::default() }
    };
    let deepest = nested(512);
    let written = deepest.to_bytes().unwrap();
    assert_eq!(FbxDocument::from_bytes(&written).unwrap().nodes, deepest.nodes);
    assert!(nested(513).to_bytes().is_err());

    // The headers of 100,000 nodes, each in the one before
    let mut file = written[..27].to_vec();
    file.extend([0xFF, 0xFF, 0xFF, 0x7F, 0, 0, 0, 0, 0, 0, 0, 0, 0].repeat(100_000));
    assert!(FbxDocument::from_bytes(&file).is_err());

    let ascii =
        |levels: usize| FbxDocument::from_bytes(&["A: {".repeat(levels), "}".repeat(levels)].concat().into_bytes());
    assert_eq!(ascii(512).unwrap().nodes, deepest.nodes);
    assert!(ascii(513).is_err());
    assert!(ascii(1_000_000).is_err());
}

#[test]
fn nodes_with_children_need_an_end_marker() {
    let parent = FbxNode { children: vec![FbxNode::new("B").with(1)], ..FbxNode::new("A") };
    let document = FbxDocument { nodes: vec![parent], ..FbxDocument::default() };
    let mut file = document.to_bytes().unwrap();
    assert!(FbxDocument::from_bytes(&file).is_ok());
    // Without the 13 zeros at the end of A
    let end = u32::from_le_bytes(*file[27..].first_chunk().unwrap());
    file.drain(end as usize - 13..end as usize);
    file[27..31].copy_from_slice(&(end - 13).to_le_bytes());
    let error = FbxDocument::from_bytes(&file).unwrap_err().to_string();
    assert!(error.contains("has no end marker"), "{error}");
}

#[test]
fn names_have_255_bytes_at_most() {
    let document = |length| FbxDocument { nodes: vec![FbxNode::new("n".repeat(length))], ..FbxDocument::default() };
    assert!(document(255).to_bytes().is_ok());
    assert!(document(256).to_bytes().is_err());
}

/// An array's count can't make room for more than its data can give.
#[test]
fn array_sizes_are_checked() {
    let array = |count: u32, encoding: u32, data: &[u8]| {
        let mut document = FbxDocument { nodes: vec![FbxNode::new("A").with(vec![0f64])], ..FbxDocument::default() };
        document.nodes[0].properties[0] = FbxValue::Raw(data.to_vec()).into();
        let mut file = document.to_bytes().unwrap();
        // The value becomes an array: 8 more bytes for count and encoding
        let at = 27 + 13 + 1;
        file[at] = b'd';
        file.splice(at + 1..at + 1, [count.to_le_bytes(), encoding.to_le_bytes()].concat());
        let end = u32::from_le_bytes(*file[27..].first_chunk().unwrap()) + 8;
        file[27..31].copy_from_slice(&end.to_le_bytes());
        file[35] += 8;
        FbxDocument::from_bytes(&file).map(|d| d.nodes[0].properties[0].clone())
    };
    let zeros = |count| {
        let mut property = FbxProperty::from(vec![0f64; count]);
        property.compressed = Some(true);
        let document = FbxDocument { nodes: vec![FbxNode::new("A").with(property)], ..FbxDocument::default() };
        document.to_bytes().unwrap()[27 + 13 + 1 + 13..].to_vec()
    };
    assert_eq!(array(1, 0, &[0; 8]).unwrap(), vec![0f64].into());
    assert!(array(2, 0, &[0; 8]).is_err());
    assert!(array(1, 2, &[0; 8]).is_err());
    assert!(array(1, 1, &[0; 8]).is_err());
    // What follows the stream doesn't matter, but too little data does
    assert_eq!(array(10, 1, &zeros(10)[..30]).unwrap(), vec![0f64; 10].into());
    assert!(array(11, 1, &zeros(10)[..30]).is_err());
    for count in [100_000, 0x0FFF_FFFF, 0x1000_0000, 0x7FFF_FFFF, 0xFFFF_FFFF] {
        assert!(array(count, 1, &zeros(10)[..30]).is_err(), "{count}");
        assert!(array(count, 0, &[0; 8]).is_err(), "{count}");
    }
    // As much as deflate can make of so few bytes
    assert_eq!(array(1_000_000, 1, &zeros(1_000_000)).unwrap(), vec![0f64; 1_000_000].into());
    // Without values, the stream isn't looked at
    assert_eq!(array(0, 1, &[1, 2, 3]).unwrap(), Vec::<f64>::new().into());
}
