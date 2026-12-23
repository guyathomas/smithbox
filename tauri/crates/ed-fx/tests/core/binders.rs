//! Random binders and edits, as C# does them, and binders that are damaged.

use crate::world::{fixture, sample};
use ed_fx::core::binders::*;
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd3, Bnd4, DcxType, ReadOptions};
use sb_project::project_model::{FileData, FileEntry};
use sb_project::vfs::VfsPath;
use serde::Deserialize;
use std::fmt::Write;

fn from_hex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap()).collect()
}

fn to_hex(data: &[u8]) -> String {
    data.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02X}").unwrap();
        text
    })
}

/// "id name content", with the content of a table in hex.
fn parts(text: &str) -> (i32, &str, Vec<u8>) {
    let mut parts = text.splitn(3, ' ');
    let mut next = || parts.next().unwrap();
    let (id, name, content) = (next(), next(), next());
    let content = if EffectTable::is_table(name) { from_hex(content) } else { content.as_bytes().to_vec() };
    (id.parse().unwrap(), name, content)
}

fn files(texts: &[String]) -> Vec<BinderFile> {
    let file = |text: &String| {
        let (id, name, content) = parts(text);
        BinderFile::new(FileFlags::FLAG1, id, Some(name.to_owned()), content)
    };
    texts.iter().map(file).collect()
}

fn texts(files: &[BinderFile]) -> Vec<String> {
    let text = |file: &BinderFile| {
        let name = file.name.as_deref().unwrap();
        let is_table = EffectTable::is_table(name);
        let content = if is_table { to_hex(&file.bytes) } else { String::from_utf8(file.bytes.clone()).unwrap() };
        format!("{} {name} {content}", file.id)
    };
    files.iter().map(text).collect()
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FfxCase {
    scheme: String,
    files: Vec<String>,
    remove: Vec<String>,
    add: Vec<String>,
    replace: Vec<String>,
    /// "id fromId length", the length of the record that it had before
    records_to_add: Vec<String>,
    records_to_remove: Vec<i32>,
    after: Vec<String>,
    missing: Vec<String>,
    removed: Vec<String>,
    counts: [usize; 2],
    unread: Vec<String>,
}

#[test]
fn edits_of_the_older_binders() {
    let cases: Vec<FfxCase> = fixture("binders_ffx");
    assert_eq!(cases.len(), 170);
    for (index, case) in cases.iter().enumerate() {
        let mut files = files(&case.files);
        assert_eq!(format!("{:?}", IdScheme::of(&files)), case.scheme, "{index}");
        let add: Vec<_> = case.add.iter().map(|text| parts(text)).collect();
        let replace: Vec<_> = case.replace.iter().map(|text| parts(text)).collect();
        let numbers = |text: &String| text.split(' ').map(|n| n.parse().unwrap()).collect::<Vec<i32>>();
        let records: Vec<_> = case.records_to_add.iter().map(numbers).collect();
        let kept = |length: i32| [("PARAMETER.SFXPARAM".to_owned(), vec![9; length as usize])].into();
        let kept: Vec<TableRecords> = records.iter().map(|record| kept(record[2])).collect();
        let edit = BinderEdit {
            remove: case.remove.iter().map(String::as_str).collect(),
            add: add.iter().map(|(id, name, bytes)| NewEffect { name, bytes, id: *id }).collect(),
            replace: replace.iter().map(|(_, name, bytes)| (*name, &**bytes)).collect(),
            remove_records: case.records_to_remove.clone(),
            add_records: records
                .iter()
                .zip(&kept)
                .map(|(record, kept)| RecordAdd {
                    id: record[0],
                    kept: (record[2] > 0).then_some(kept),
                    is_replacing: false,
                    copy_of: Some(record[1]),
                })
                .collect(),
        };
        let report = apply(&mut files, &edit);
        assert_eq!(texts(&files), case.after, "{index}");
        assert_eq!(report.missing, case.missing, "{index}");
        assert_eq!([report.records_added, report.records_removed], case.counts, "{index}");
        assert_eq!(report.unread_tables, case.unread, "{index}");
        let line = |id: &i32, table: &str, record: &[u8]| format!("{id} {table} {}", to_hex(record));
        let removed = report.removed_records.iter();
        let mut removed: Vec<_> = removed
            .flat_map(|(id, tables)| tables.iter().map(move |(table, record)| line(id, table, record)))
            .collect();
        removed.sort();
        assert_eq!(removed, case.removed, "{index}");
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fxr3Case {
    files: Vec<String>,
    /// "remove name stem isThere" or "add name stem copyOf content"
    edits: Vec<String>,
    after: Vec<String>,
    looked: String,
}

#[test]
fn edits_of_the_newer_binders() {
    let cases: Vec<Fxr3Case> = fixture("binders_fxr3");
    assert_eq!(cases.len(), 90);
    for (index, case) in cases.iter().enumerate() {
        let mut files = files(&case.files);
        for edit in &case.edits {
            let parts: Vec<_> = edit.split(' ').collect();
            let given = |part: usize| (parts[part] != "-").then_some(parts[part]);
            if parts[0] == "remove" {
                let is_there = remove_fxr3_effect(&mut files, parts[1], parts[2]);
                assert_eq!(is_there.to_string(), parts[3], "{index}");
                continue;
            }
            let list = NewList { copy_of: given(3), content: given(4).map(str::as_bytes) };
            add_fxr3_effect(&mut files, parts[1], parts[2], b"new".to_vec(), list);
        }
        assert_eq!(texts(&files), case.after, "{index}");
        let (stem, id) = case.looked.split_once(' ').unwrap();
        let found = resource_list(&files, stem).map_or(-1, |place| files[place].id);
        assert_eq!(found.to_string(), id, "{index}");
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ResourceCase {
    files: Vec<String>,
    /// "name|content|template|folder|isBanded|the full name it gets"
    adds: Vec<String>,
    after: Vec<String>,
}

#[test]
fn resources_that_are_added() {
    let cases: Vec<ResourceCase> = fixture("resources");
    assert_eq!(cases.len(), 220);
    for (index, case) in cases.iter().enumerate() {
        let mut files = files(&case.files);
        for add in &case.adds {
            let parts: Vec<_> = add.split('|').collect();
            let new = NewResource {
                file_name: parts[0],
                bytes: parts[1].as_bytes(),
                template: (parts[2] != "-").then_some(parts[2]),
                folder: parts[3],
                is_banded: parts[4] == "true",
            };
            assert_eq!(add_resource(&mut files, &new), parts[5], "{index}: {add}");
        }
        assert_eq!(texts(&files), case.after, "{index}");
    }
}

#[test]
fn kinds_of_files() {
    let kind = |name| classify(name, ".fxr");
    assert_eq!(kind("a\\F000620400.FXR"), FileKind::Effect(620_400));
    assert_eq!(kind("f-0000005.fxr"), FileKind::Effect(-5));
    assert_eq!(kind("S1_A.tpf.dcx"), FileKind::Texture("S1_A".to_owned()));
    assert_eq!(kind("sfx/s0003.flver"), FileKind::Model("s0003".to_owned()));
    assert_eq!(kind("s000010.flv"), FileKind::Model("s000010".to_owned()));
    assert_eq!(kind("s04002.ANIBND"), FileKind::Animation("s04002".to_owned()));
    assert_eq!(kind("f000620400.ffxreslist"), FileKind::ResourceList("f000620400".to_owned()));
    assert_eq!(kind("sfxParameter.sfxparam"), FileKind::EffectTable);
    for other in ["", "f1.ffx", "f.fxr", "fx1.fxr", "f99999999999.fxr", "s.tpf", "x1.tpf", "s1.hkx", "s1.fxr"] {
        assert_eq!(kind(other), FileKind::Other, "{other}");
    }
}

/// A binder of the kind, with an effect, a table and a texture.
fn binder(is_bnd3: bool, compression: DcxType) -> Vec<u8> {
    let table = [b"sfxd\x01\0\0\0\x01\0\0\0\x20\0\0\0".to_vec(), vec![0; 16], vec![3, 0, 0, 0, 9, 9, 9, 9]].concat();
    let new = |id, name: &str, data| BinderFile::new(FileFlags::FLAG1, id, Some(name.to_owned()), data);
    let files = vec![
        new(0, "sfx\\f0000003.ffx", sample("ds2_random8.bin")),
        new(1, "sfx\\debug.sfxparam", table),
        new(100_000, "sfx\\s000010.tpf", b"TPF\0".to_vec()),
    ];
    let mut binder = match is_bnd3 {
        true => SfxBinder::Bnd3(Bnd3::default()),
        false => SfxBinder::Bnd4(Bnd4::default()),
    };
    *binder.files_mut() = files;
    let plain = binder.to_bytes().unwrap();
    match compression {
        DcxType::None => plain,
        _ => sb_containers::compress(&plain, compression).unwrap(),
    }
}

/// The names of what can be read. The rest only has to end without a panic.
fn read(data: &[u8]) -> Option<Vec<String>> {
    let options = ReadOptions::default();
    let reader = SfxReader::open(data.to_vec(), true, &options);
    if let Ok(reader) = &reader {
        reader.files().iter().for_each(|file| _ = reader.read(file));
    }
    let (mut binder, _) = SfxBinder::read(data, true, &options).ok()?;
    let edit = BinderEdit { remove_records: vec![3], ..BinderEdit::default() };
    apply(binder.files_mut(), &edit);
    let _ = binder.to_bytes();
    Some(binder.files().iter().filter_map(|file| file.name.clone()).collect())
}

#[test]
fn damaged_binders_never_panic() {
    for is_bnd3 in [true, false] {
        for compression in [DcxType::None, DcxType::DcxDflt10000_24_9] {
            let data = binder(is_bnd3, compression);
            assert_eq!(read(&data).unwrap().len(), 3);
            let mut random = 77u32;
            let mut next = |limit: usize| {
                random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (random >> 8) as usize % limit
            };
            for length in (0..200).chain((200..data.len()).step_by(97)) {
                read(&data[..length.min(data.len())]);
            }
            for _ in 0..1500 {
                let mut data = data.clone();
                for _ in 0..=next(3) {
                    // Most of them where the headers are
                    let at = if next(4) == 0 { next(data.len()) } else { next(240.min(data.len())) };
                    data[at] = [0, 1, 0x7F, 0x80, 0xFF, next(256) as u8][next(6)];
                }
                read(&data);
            }
        }
    }
}

#[test]
fn a_binder_is_read_once_of_two() {
    let entry = |name: &str| -> FileEntry {
        FileData {
            path: VfsPath::new(&format!("/sfx/{name}")).unwrap(),
            name: String::new(),
            extension: "ffxbnd".into(),
            archive: "".into(),
            is_added: false,
        }
        .into()
    };
    let list = ["b.ffxbnd", "B.ffxbnd.dcx", "a.ffxbnd", "c.ffxbnd.dcx"].map(entry);
    let paths =
        |is_ffx| read_order(&list, is_ffx).iter().map(|file| file.path.file_name().to_owned()).collect::<Vec<_>>();
    assert_eq!(paths(false), ["a.ffxbnd", "b.ffxbnd", "B.ffxbnd.dcx", "c.ffxbnd.dcx"]);
    assert_eq!(paths(true), ["a.ffxbnd", "B.ffxbnd.dcx", "c.ffxbnd.dcx"]);
}
