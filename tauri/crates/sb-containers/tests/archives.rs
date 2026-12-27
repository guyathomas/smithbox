mod common;

use common::*;
use sb_containers::{
    bhd5::{self, AesKey, FileHeader, Range, ShaHash},
    from_path_hash, Bhd5, BhdDictionary, BinderArchive, Game,
};
use serde_json::Value;

fn ranges(value: &Value) -> Vec<Range> {
    let offsets: Vec<i64> = get(value);
    offsets.chunks(2).map(|r| Range { start_offset: r[0], end_offset: r[1] }).collect()
}

fn bhd(value: &Value, game: bhd5::Game) -> Bhd5 {
    let file = |f: &Value| FileHeader {
        file_name_hash: get(&f["FileNameHash"]),
        padded_file_size: get(&f["PaddedFileSize"]),
        unpadded_file_size: get(&f["UnpaddedFileSize"]),
        file_offset: get(&f["FileOffset"]),
        sha_hash: f["Sha"]
            .is_object()
            .then(|| ShaHash { hash: hex(&f["Sha"]["Hash"]).try_into().unwrap(), ranges: ranges(&f["Sha"]["Ranges"]) }),
        aes_key: f["Aes"]
            .is_object()
            .then(|| AesKey { key: hex(&f["Aes"]["Key"]).try_into().unwrap(), ranges: ranges(&f["Aes"]["Ranges"]) }),
    };
    let buckets = value["Buckets"].as_array().unwrap();
    Bhd5 {
        format: game,
        big_endian: get(&value["BigEndian"]),
        unk05: get(&value["Unk05"]),
        // Null in the headers without one
        salt: get::<Option<String>>(&value["Salt"]).unwrap_or_default(),
        buckets: buckets.iter().map(|b| b.as_array().unwrap().iter().map(file).collect()).collect(),
    }
}

#[test]
fn bhd5_matches_dotnet() {
    for (i, case) in cases(&json("bhd5.json")).iter().enumerate() {
        let game: bhd5::Game = get(&case["Game"]);
        let name = format!("case {i} {game:?}");
        assert_eq!(bhd(&case["Source"], game).write().unwrap(), hex(&case["Written"]), "{name}");

        let file = hex(&case["File"]);
        let read = Bhd5::read(&file, game).unwrap();
        assert_eq!(read, bhd(&case["Read"], game), "{name}");
        assert_eq!(read.write().unwrap(), hex(&case["Rewritten"]), "{name}");

        check_damaged(&name, &file, &case["Damaged"], |data| Bhd5::read(data, game)?.write());
    }
}

#[test]
fn file_decryption_matches_dotnet() {
    for case in cases(&json("bhd5_decrypt.json")) {
        let key = AesKey { key: payload("noise", 16).try_into().unwrap(), ranges: ranges(&case["Ranges"]) };
        let mut data = payload("text", 0x30);
        let result = key.decrypt(&mut data);
        assert_eq!(result.is_ok(), case["Error"].is_null(), "{case}");
        if result.is_ok() {
            assert_eq!(data, hex(&case["Data"]), "{case}");
        }
    }
}

#[test]
fn parts_of_files_are_decrypted_as_the_whole_is() {
    let ranges = vec![
        Range { start_offset: 16, end_offset: 80 },
        Range { start_offset: -1, end_offset: -1 },
        Range { start_offset: 96, end_offset: 112 },
    ];
    let key = AesKey { key: payload("noise", 16).try_into().unwrap(), ranges };
    let file = FileHeader { file_offset: 5, padded_file_size: 128, aes_key: Some(key), ..FileHeader::default() };
    let bdt = payload("text", 200);
    let whole = file.read_file(&bdt).unwrap();
    for start in 0..=128 {
        for end in start..=128 {
            assert_eq!(file.read_part(&bdt, start, end - start).unwrap(), whole[start..end], "{start} {end}");
        }
    }
    assert!(file.read_part(&bdt, 100, 29).is_err());
}

#[test]
fn archives_match_dotnet() {
    for case in cases(&json("archive/archives.json")) {
        let game: Game = get(&case["Game"]);
        let root = path(&format!("archive/{}", case["Game"].as_str().unwrap()));
        let (bhd, bdt) = (root.join(case["Bhd"].as_str().unwrap()), root.join(case["Bdt"].as_str().unwrap()));
        let archive = BinderArchive::open(&bhd, &bdt, game).unwrap();
        assert_eq!(archive.bhd_was_encrypted(), case["WasEncrypted"], "{game:?}");

        let found: Vec<_> = get::<Vec<String>>(&case["Found"]).iter().map(|name| root.join(name)).collect();
        assert_eq!(BinderArchive::find_bhds(&root, game), found, "{game:?}");

        let files: Vec<_> = archive.files().collect();
        assert_eq!(files.len(), cases(&case["Files"]).len(), "{game:?}");
        for (file, expected) in files.into_iter().zip(cases(&case["Files"])) {
            assert_eq!(file.file_name_hash, expected["FileNameHash"], "{game:?}");
            assert_eq!(archive.read_file(file).unwrap(), hex(&expected["Data"]), "{game:?}");
            let from_hash = archive.file_from_hash(file.file_name_hash).unwrap();
            assert_eq!(archive.read_file(from_hash).unwrap(), hex(&expected["FromHash"]), "{game:?}");
        }
        let missing = archive.file_from_hash(get(&case["Missing"]));
        assert_eq!(missing.is_some(), case["HasMissing"], "{game:?}");
    }
}

#[test]
fn games_match_dotnet() {
    let json = json("archive/games.json");
    let games: Vec<Game> = cases(&json).iter().map(|case| get(&case["Game"])).collect();
    assert_eq!(games, Game::ALL.iter().copied().filter(|game| games.contains(game)).collect::<Vec<_>>());
    assert_eq!(games.len(), Game::ALL.len());
    for (game, case) in games.into_iter().zip(cases(&json)) {
        assert_eq!(game.bhd_game(), get(&case["BhdGame"]), "{game:?}");
        // Null when the C# library throws
        let names: Vec<String> = get::<Option<_>>(&case["Archives"]).unwrap_or_default();
        assert_eq!(BinderArchive::archive_names(game), names, "{game:?}");
    }
}

#[test]
fn path_hashes_match_dotnet() {
    let json = json("hashes.json");
    for case in cases(&json["Paths"]) {
        let path: String = get(&case["Path"]);
        assert_eq!(from_path_hash(&path), case["Binder"], "{path:?}");
        assert_eq!(BhdDictionary::compute_hash(&path, bhd5::Game::DarkSouls3), case["Bhd32"], "{path:?}");
        assert_eq!(BhdDictionary::compute_hash(&path, bhd5::Game::EldenRing), case["Bhd64"], "{path:?}");
    }

    for case in cases(&json["Dictionaries"]) {
        let dictionary = BhdDictionary::new(json["DictionaryText"].as_str().unwrap(), get(&case["Game"]));
        for path in cases(&case["Paths"]) {
            let hash = dictionary.hash(path["Path"].as_str().unwrap());
            assert_eq!(dictionary.path(hash), path["Found"].as_str(), "{path}");
        }
    }
}

/// Every character of the basic plane, compared by the hash of a path with it.
#[test]
fn lowercase_matches_dotnet() {
    let json = json("hashes.json");
    let chars = |key: &str| json[key].as_str().unwrap().chars().collect::<Vec<_>>();
    let lowered: std::collections::HashMap<_, _> = chars("Upper").into_iter().zip(chars("Lower")).collect();
    let mut wrong = Vec::new();
    for c in (0..0x10000).filter_map(char::from_u32) {
        let lower = *lowered.get(&c).unwrap_or(&c);
        let lower = if lower == '\\' { '/' } else { lower };
        let expected = format!("/{lower}/").encode_utf16().fold(0u64, |h, unit| h * 0x85 + u64::from(unit));
        if BhdDictionary::compute_hash(&format!("/{c}/"), bhd5::Game::EldenRing) != expected {
            wrong.push(format!("U+{:04X}", c as u32));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}
