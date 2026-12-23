//! What is inside an archive is checked too. The lists were compared with GameReadChecker of the C# program.

use std::path::Path;

use sb_containers::binder::FileFlags;
use sb_containers::{compress, write_file, BinderFile, Bnd3, Bnd4, Bxf4, DcxType, Game, ReadOptions};
use sb_gameread::{check, GameReadProfile, ReadError};
use sb_io::SoulsFile;

/// A file of the fixtures with a few bytes changed.
fn load(path: &str, edits: &[(usize, u8)]) -> Vec<u8> {
    let (name, file) = path.split_once('/').unwrap();
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut data = std::fs::read(crates.join(name).join("tests/fixtures").join(file)).unwrap();
    for &(at, byte) in edits {
        data[at] = byte;
    }
    data
}

fn files_of<const N: usize>(files: [(&str, Vec<u8>); N]) -> Vec<BinderFile> {
    let files = files.into_iter().zip(0..);
    files
        .map(|((name, bytes), id)| BinderFile { id, name: Some(name.to_owned()), bytes, ..Default::default() })
        .collect()
}

/// `file: rule offset` for each problem, in the order of the results.
fn try_found(
    game: Game,
    name: &str,
    data: &[u8],
    split_data: Option<&[u8]>,
    options: &ReadOptions,
) -> Result<Vec<String>, ReadError> {
    let results = check(GameReadProfile::of(game).unwrap(), name, data, split_data, options)?;
    let issues = results.iter().flat_map(|result| {
        result.report.issues.iter().map(|issue| format!("{}: {} {}", result.file, issue.rule, issue.offset))
    });
    Ok(issues.collect())
}

fn found(game: Game, name: &str, data: &[u8], split_data: Option<&[u8]>) -> Vec<String> {
    try_found(game, name, data, split_data, &ReadOptions::default()).unwrap()
}

#[test]
fn files_in_archives_are_checked() {
    let effect = load("sb-gameread/fxr/ER.fxr", &[]);
    let inner = Bnd4 { files: files_of([(r"N:\GR\sfx\f000000002.fxr", effect.clone())]), ..Default::default() };
    let inner = write_file(&inner, DcxType::DcxDflt10000_24_9).unwrap();
    let archive = Bnd4 {
        files: files_of([
            // The second row has the ID of the first
            (r"N:\GR\param\Test.param", load("sb-params/params/ER_ShopLineupParam.param", &[(0x40, 9), (0x58, 9)])),
            (r"N:\GR\msg\アイテム.fmg", load("sb-gameread/fmg/wide.fmg", &[(1, 1)])),
            ("/sfx/f000000001.fxr", effect),
            ("inner.objbnd.dcx", inner),
            // Neither of these two is opened: the first is broken, and the second has a loader of its own
            ("broken.objbnd", load("sb-gameread/fxr/some.ffxbnd", &[(4, 1)])),
            ("face.fgbnd", load("sb-gameread/fxr/some.ffxbnd", &[])),
            (
                "cut.fxr.dcx",
                compress(&load("sb-gameread/fxr/ER.fxr", &[(0x17, 0x7F)]), DcxType::DcxDflt10000_24_9).unwrap(),
            ),
        ]),
        ..Default::default()
    };
    let data = write_file(&archive, DcxType::DcxDflt10000_24_9).unwrap();
    let expected = [
        "Test.param: PARAM-SharedId 88",
        "アイテム.fmg: FMG-Format 1",
        "inner.objbnd.dcx > f000000002.fxr: FXR-Id 12",
        "broken.objbnd: BND-Closed 4",
        "cut.fxr.dcx: FXR-Data 16",
    ];
    assert_eq!(found(Game::Er, r"N:\GR\o1000.objbnd.dcx", &data, None), expected);
}

#[test]
fn files_in_the_data_of_a_split_archive_are_checked() {
    let archive = Bxf4 {
        files: files_of([
            ("a.fmg", load("sb-gameread/fmg/wide.fmg", &[(8, 0)])),
            ("b.param", load("sb-params/params/ER_ShopLineupParam.param", &[(0x2C, 0xFF)])),
        ]),
        ..Default::default()
    };
    let (mut header, data) = archive.write().unwrap();
    assert_eq!(
        found(Game::Er, "m10.tpfbhd", &header, Some(&data)),
        ["a.fmg: FMG-Encoding 8", "b.param: PARAM-Format 0"]
    );
    // Without the data, only the header can be checked
    header[0x10] = 0;
    assert_eq!(found(Game::Er, "m10.tpfbhd", &header, None), [": BND-HeaderSize 16"]);
}

/// An archive of the game with a text whose compression has a header that isn't known. Only with a fallback can it be opened.
fn unknown_compression(game: Game) -> Vec<u8> {
    let mut files = files_of([("a.fmg", load("sb-gameread/fmg/narrow.fmg", &[(8, 0)]))]);
    files[0].flags |= FileFlags::COMPRESSED;
    files[0].compression_type = DcxType::DcxDflt10000_24_9;
    let archive = match game {
        Game::Ds1r => Bnd3 { files, ..Default::default() }.to_bytes(),
        _ => Bnd4 { files, ..Default::default() }.to_bytes(),
    };
    let mut data = archive.unwrap();
    let compression = data.windows(4).position(|bytes| bytes == b"DCX\0").unwrap();
    data[compression + 0x13] = 0x34;
    data
}

#[test]
fn files_with_an_unknown_compression_are_opened_when_the_project_wants_it() {
    for game in [Game::Ds2s, Game::Ds1r] {
        let data = unknown_compression(game);
        let mut options = ReadOptions { ignore_asserts: true, dcx_fallback: DcxType::fallback_for(game) };
        let found = try_found(game, "a.objbnd", &data, None, &options);
        assert!(found.unwrap().contains(&"a.fmg: FMG-Encoding 8".to_owned()), "{game:?}");
        options.dcx_fallback = None;
        assert!(try_found(game, "a.objbnd", &data, None, &options).is_err(), "{game:?}");
    }
}

/// The C# loses what it has found before.
#[test]
fn what_is_fatal_in_one_file_counts_when_another_cannot_be_checked() {
    let try_with = |edit| {
        let text = load("sb-gameread/fmg/narrow.fmg", &[edit]);
        let files = files_of([("a.fmg", text), ("b.objbnd", unknown_compression(Game::Ds2s))]);
        let data = Bnd4 { files, ..Default::default() }.to_bytes().unwrap();
        try_found(Game::Ds2s, "a.objbnd", &data, None, &ReadOptions::default())
    };
    assert_eq!(try_with((1, 1)).unwrap(), ["a.fmg: FMG-Format 1"]);
    assert!(try_with((8, 0)).is_err(), "the game loads a text with the wrong encoding");
}

/// Read as little endian, 128 files are more than two billion. The C# fails there, for it makes room for all of them first.
#[test]
fn an_archive_of_a_console_can_have_any_number_of_files() {
    for count in [127, 128, 384] {
        let files = (0..count).map(|id| BinderFile { id, name: Some(id.to_string()), ..Default::default() }).collect();
        let data = Bnd4 { files, big_endian: true, ..Default::default() }.to_bytes().unwrap();
        assert_eq!(found(Game::Er, "a.objbnd", &data, None)[0], ": BND-Endian 9", "{count}");
    }
}
