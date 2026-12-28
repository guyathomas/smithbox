mod common;

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use common::TempFolder;
use sb_containers::bhd5::{self, FileHeader};
use sb_containers::{Bhd5, BhdDictionary};
use sb_contract::{AppError, Descriptor, ErrorCode, ProjectType, VanillaStatus};
use sb_project::vfs::{english, FileSystem, OpenOptions, ProjectFiles, Source, VfsPath, Warning, WriteOptions};
use serde::Deserialize;

fn path(path: &str) -> VfsPath {
    VfsPath::new(path).unwrap()
}

fn options(prefer_loose: bool) -> OpenOptions {
    let dictionaries = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src/Smithbox.Data/Assets/UXM Dictionaries");
    OpenOptions { prefer_loose, dictionaries, text: english() }
}

fn descriptor(folder: &TempFolder, project_type: ProjectType) -> Descriptor {
    let text = |path: &str| folder.path(path).display().to_string();
    Descriptor { project_path: text("project"), data_path: text("game"), project_type, ..Descriptor::default() }
}

fn open_with(folder: &TempFolder, project_type: ProjectType, prefer_loose: bool) -> (ProjectFiles, Vec<Warning>) {
    ProjectFiles::open(&descriptor(folder, project_type), &options(prefer_loose), |_, _| Ok(())).unwrap()
}

fn empty() -> TempFolder {
    let folder = TempFolder::new();
    fs::create_dir_all(folder.path("project")).unwrap();
    fs::create_dir_all(folder.path("game")).unwrap();
    folder
}

fn open(folder: &TempFolder) -> ProjectFiles {
    let (files, warnings) = open_with(folder, ProjectType::BB, false);
    assert_eq!(warnings, []);
    files
}

fn read(files: &dyn FileSystem, name: &str) -> Option<String> {
    files.try_read(&path(name)).unwrap().map(|data| String::from_utf8_lossy(&data).into_owned())
}

/// Waits for the comparison.
fn status(files: &ProjectFiles, name: &str) -> VanillaStatus {
    let first = files.status(&path(name));
    for _ in 0..200 {
        if files.status(&path(name)) != VanillaStatus::None {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let last = files.status(&path(name));
    assert!(first == last || first == VanillaStatus::None);
    last
}

fn hex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
}

fn fixture<T: for<'de> Deserialize<'de>>(name: &str) -> T {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/vfs").join(name);
    serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap()
}

type Tree = HashMap<String, String>;

fn put_tree(folder: &TempFolder, name: &str, tree: &Tree) {
    tree.iter().for_each(|(file, data)| folder.put(&format!("{name}/{file}"), hex(data)));
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Reading {
    game: Tree,
    project: Tree,
    cases: Vec<ReadingCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ReadingCase {
    prefer_loose: bool,
    files: Vec<ReadFile>,
    folders: Vec<ReadFolder>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ReadFile {
    path: String,
    merged: Option<String>,
    vanilla: Option<String>,
    project: Option<String>,
    game_folder: Option<String>,
    archives: Option<String>,
    status: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ReadFolder {
    path: String,
    merged: Names,
    vanilla: Names,
}

#[derive(Deserialize, Debug, PartialEq, Default)]
#[serde(rename_all = "PascalCase")]
struct Names {
    folders: Vec<String>,
    files: Vec<String>,
}

#[test]
fn files_come_from_the_same_place_as_in_dotnet() {
    let reading: Reading = fixture("reading.json");
    let folder = TempFolder::new();
    put_tree(&folder, "game", &reading.game);
    put_tree(&folder, "project", &reading.project);
    for case in reading.cases {
        let (files, warnings) = open_with(&folder, ProjectType::DS3, case.prefer_loose);
        assert_eq!(warnings, []);
        for file in case.files {
            let name = format!("{} {}", file.path, case.prefer_loose);
            let path = path(&file.path);
            for (files, expected) in [
                (files.fs(), &file.merged),
                (files.vanilla(), &file.vanilla),
                (files.project(), &file.project),
                (files.game_folder(), &file.game_folder),
                (files.archives(), &file.archives),
            ] {
                let expected = expected.as_deref().map(hex);
                assert_eq!(files.try_read(&path).unwrap().as_deref(), expected.as_deref(), "{name}");
                assert_eq!(files.exists(&path), expected.is_some(), "{name}");
                assert_eq!(files.source(&path).is_some(), expected.is_some(), "{name}");
            }
            assert_eq!(format!("{:?}", status(&files, &file.path)), file.status, "{name}");
        }
        for folder in case.folders {
            for (files, expected) in [(files.fs(), folder.merged), (files.vanilla(), folder.vanilla)] {
                let mut names = Names::default();
                for listed in files.list(&path(&folder.path)).unwrap() {
                    if listed.is_folder { &mut names.folders } else { &mut names.files }.push(listed.name);
                }
                // C# sorts by code units, this by lower case
                names.files.sort();
                assert_eq!(names, expected, "{}", folder.path);
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Saving {
    game: Tree,
    cases: Vec<SavingCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SavingCase {
    prev: bool,
    project: Tree,
}

#[test]
fn saves_leave_the_same_files_as_dotnet() {
    let saving: Saving = fixture("saving.json");
    for case in saving.cases {
        let folder = empty();
        put_tree(&folder, "game", &saving.game);
        let (files, _) = open_with(&folder, ProjectType::DES, false);
        let options = WriteOptions { prev: case.prev, backup: false };
        for text in ["first", "second"] {
            let dcx = sb_containers::DcxType::DcxDflt10000_24_9;
            let data = sb_containers::compress(text.as_bytes(), dcx).unwrap();
            files.write(&path("/map/a.bin.dcx"), &data, &options).unwrap();
            files.write(&path("/map/b.bin"), text.as_bytes(), &options).unwrap();
        }
        files.write_pair((&path("/map/c.bhd"), b"header"), (&path("/map/c.bdt"), b"data"), &options).unwrap();
        let mut expected: BTreeMap<_, _> = case.project.into_iter().map(|(name, data)| (name, hex(&data))).collect();
        if case.prev {
            // C# overwrites the plain copy without keeping the old one
            expected.insert("map/a.bin.prev".to_owned(), b"first".to_vec());
        }
        assert_eq!(folder.tree("project"), expected);
    }
}

fn make_archive(folder: &TempFolder, name: &str, files: &[(&str, &str)]) {
    let (mut headers, mut data) = (Vec::new(), b"BDF4".to_vec());
    for (path, contents) in files {
        headers.push(FileHeader {
            file_name_hash: BhdDictionary::compute_hash(path, bhd5::Game::EldenRing),
            padded_file_size: contents.len() as i32,
            unpadded_file_size: contents.len() as i64,
            file_offset: data.len() as i64,
            sha_hash: None,
            aes_key: None,
        });
        data.extend(contents.as_bytes());
    }
    let mut bhd = Bhd5::new(bhd5::Game::EldenRing);
    bhd.buckets = vec![headers];
    folder.put(&format!("game/{name}.bhd"), bhd.write().unwrap());
    folder.put(&format!("game/{name}.bdt"), data);
}

#[test]
fn archives_that_cannot_be_opened_are_skipped() {
    let folder = empty();
    folder.put("game/Data0.bhd", "BHD5 but damaged");
    folder.put("game/Data0.bdt", "x");
    make_archive(&folder, "Data1", &[("/a.bin", "Data1")]);
    fs::remove_file(folder.path("game/Data1.bdt")).unwrap();
    make_archive(&folder, "Data2", &[("/a.bin", "Data2"), ("/Sound/B.bin", "b")]);
    make_archive(&folder, "sd/sd", &[("/a.bin", "sd"), ("/c.bin", "c")]);

    let mut progress = Vec::new();
    let (files, warnings) =
        ProjectFiles::open(&descriptor(&folder, ProjectType::AC6), &options(false), |done, count| {
            progress.push((done, count));
            Ok(())
        })
        .unwrap();
    assert_eq!(progress, [(0, 4), (1, 4), (2, 4), (3, 4), (4, 4)]);
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(warnings[0].message.contains("Data0.bhd") && warnings[1].message.contains("Data1.bhd"));
    assert!(warnings.iter().all(|warning| warning.error.is_some()));

    assert_eq!(read(files.fs(), "/A.bin").unwrap(), "Data2", "the first archive wins");
    assert_eq!(read(files.fs(), "c.bin").unwrap(), "c");
    assert_eq!(read(files.fs(), "sound/b.BIN").unwrap(), "b");
    assert_eq!(files.fs().source(&path("c.bin")), Some(Source::Archive(folder.path("game/sd/sd.bhd"))));

    let result = ProjectFiles::open(&descriptor(&folder, ProjectType::AC6), &options(false), |done, _| match done {
        0 => Ok(()),
        _ => Err(AppError::cancelled()),
    });
    assert_eq!(result.err().unwrap().code, ErrorCode::Cancelled);
}

#[test]
fn folders_that_are_missing() {
    let folder = empty();
    fs::remove_dir(folder.path("game")).unwrap();
    let (files, warnings) = open_with(&folder, ProjectType::DS3, false);
    assert_eq!(warnings.len(), 1);
    assert_eq!(read(files.fs(), "a.bin"), None);
    assert_eq!(files.fs().read(&path("a.bin")).unwrap_err().code, ErrorCode::Io);

    // The project's folder goes away: its files aren't taken for deleted, and the folder isn't made anew
    folder.put("project/a.bin", "a");
    fs::remove_dir_all(folder.path("project")).unwrap();
    assert!(files.fs().try_read(&path("a.bin")).is_err());
    assert!(files.fs().list(&path("/")).is_err());
    assert!(files.write(&path("a.bin"), b"x", &WriteOptions::default()).is_err());
    assert!(!folder.path("project").exists());
    for path in ["", " ", "/nowhere/at/all"] {
        let descriptor = Descriptor { project_path: path.to_owned(), ..descriptor(&folder, ProjectType::BB) };
        assert!(ProjectFiles::open(&descriptor, &options(false), |_, _| Ok(())).is_err(), "{path}");
    }
}

#[test]
fn paths_stay_inside() {
    for (given, expected) in [
        ("map/a.bin", "/map/a.bin"),
        ("\\map\\\\a.bin\\", "/map/a.bin"),
        (" /map/./a.bin ", "/map/a.bin"),
        ("", "/"),
        ("/", "/"),
        ("/.smithbox/x.json", "/.smithbox/x.json"),
        ("/武器/a..b", "/武器/a..b"),
        ("/console/com10.bin", "/console/com10.bin"),
    ] {
        assert_eq!(path(given).as_str(), expected);
    }
    let refused = [
        "..",
        "../x",
        "/map/../../x",
        "\\..\\x",
        "map/..",
        "C:\\x",
        "c:x",
        "\\\\?\\C:\\x",
        "a.bin:stream",
        "a\0b",
        "a\nb",
        "a*b",
        "a.bin.",
        "map /x",
        ".../x",
        "con",
        "map/NUL.txt",
        "aux .bin",
        "com1",
        "LPT9.x",
        "COM¹",
    ];
    for given in refused {
        assert_eq!(VfsPath::new(given).unwrap_err().code, ErrorCode::Invalid, "{given}");
        assert!(serde_json::from_value::<VfsPath>(given.into()).is_err());
    }
    let a = path("/Map/A.bin");
    assert_eq!(a, path("map/a.BIN"));
    assert_eq!((a.file_name(), a.parent().as_str(), a.relative()), ("A.bin", "/Map", "Map/A.bin"));
    assert_eq!(path("a").parent(), VfsPath::root());
    assert_eq!(a.with_suffix(".prev").unwrap().as_str(), "/Map/A.bin.prev");
    assert!(a.join("../../..").is_err());
}

#[test]
fn files_are_found_in_any_case() {
    let folder = empty();
    folder.put("project/Map/MapStudio/M10.msb", "old");
    folder.put("game/PARAM/a.bin", "game");
    let files = open(&folder);
    assert_eq!(read(files.fs(), "/map/mapstudio/m10.msb").unwrap(), "old");
    assert_eq!(read(files.fs(), "/param/A.BIN").unwrap(), "game");
    assert_eq!(files.fs().list(&path("map/MAPSTUDIO")).unwrap()[0].name, "M10.msb");

    // Written over the file that is there, and beside it
    files.write(&path("/map/mapstudio/m10.msb"), b"new", &WriteOptions::NO_COPIES).unwrap();
    files.write(&path("/map/mapstudio/sub/m11.msb"), b"11", &WriteOptions::NO_COPIES).unwrap();
    assert_eq!(folder.names("project"), ["Map/MapStudio/M10.msb", "Map/MapStudio/sub/m11.msb"]);
    assert_eq!(folder.text("project/Map/MapStudio/M10.msb").unwrap(), "new");
}

#[cfg(target_os = "linux")]
#[test]
fn an_exact_match_wins() {
    let folder = empty();
    folder.put("project/A/x.bin", "upper");
    folder.put("project/a/x.bin", "lower");
    folder.put("project/a/y.bin", "y");
    let files = open(&folder);
    assert_eq!(read(files.fs(), "A/x.bin").unwrap(), "upper");
    assert_eq!(read(files.fs(), "a/x.bin").unwrap(), "lower");
    assert_eq!(read(files.fs(), "A/y.bin").unwrap(), "y");
}

#[test]
fn a_file_that_cannot_be_read_is_not_replaced_by_the_games() {
    let folder = empty();
    folder.put("game/a.bin", "game");
    // Any user can read what root made, so a link that leads to itself stands for a file that can't be read
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("a.bin", folder.path("project/a.bin")).unwrap();
        let files = open(&folder);
        assert!(files.fs().exists(&path("a.bin")));
        let error = files.fs().try_read(&path("a.bin")).unwrap_err();
        assert!(error.code == ErrorCode::Io && error.message.contains("/a.bin"), "{error:?}");
    }
}

#[test]
fn copies_of_the_old_file() {
    let folder = empty();
    folder.put("project/a/x.bin", "1");
    folder.put("project/b/x.bin", "1");
    let files = open(&folder);
    let both = WriteOptions { prev: true, backup: true };
    for text in ["2", "3"] {
        for name in ["a/x.bin", "b/x.bin", "new.bin"] {
            files.write(&path(name), text.as_bytes(), &both).unwrap();
        }
    }
    assert_eq!(folder.text("project/a/x.bin.prev").unwrap(), "2");
    assert_eq!(folder.text("project/new.bin.prev").unwrap(), "2");
    assert!(!folder.names("project").iter().any(|name| name.ends_with(".bak")));
    // Four of x.bin and one of new.bin, none over another
    let mut backups: Vec<_> = folder.tree("project/.backup").into_values().collect();
    backups.sort();
    assert_eq!(backups, [b"1", b"1", b"2", b"2", b"2"]);
}

#[test]
fn the_games_own_files_are_kept_once() {
    let folder = empty();
    folder.put("game/a.bin", "original");
    let descriptor =
        Descriptor { project_path: folder.path("game").display().to_string(), ..descriptor(&folder, ProjectType::BB) };
    let (files, _) = ProjectFiles::open(&descriptor, &options(false), |_, _| Ok(())).unwrap();
    for text in ["1", "2"] {
        files.write(&path("a.bin"), text.as_bytes(), &WriteOptions::default()).unwrap();
    }
    assert_eq!(folder.text("game/a.bin.bak").unwrap(), "original");
    assert_eq!(folder.text("game/a.bin.prev").unwrap(), "1");
}

#[test]
fn a_hook_can_stop_a_write() {
    let folder = empty();
    folder.put("project/a.bin", "old");
    let files = open(&folder);
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = calls.clone();
    files.before_write(move |written| {
        counted.fetch_add(written.len(), Relaxed);
        match written[0].1 {
            b"bad" => Err(AppError::refused("no")),
            _ => Ok(()),
        }
    });
    let options = WriteOptions { prev: true, backup: true };
    let error = files.write(&path("a.bin"), b"bad", &options).unwrap_err();
    assert_eq!(error, AppError::refused("no"));
    assert_eq!(folder.names("project"), ["a.bin"]);
    assert_eq!(folder.text("project/a.bin").unwrap(), "old");
    files.write_pair((&path("b.bhd"), b"b"), (&path("b.bdt"), b"b"), &options).unwrap();
    assert_eq!(calls.load(Relaxed), 3);

    // The write after a hook that panicked works
    files.before_write(|_| panic!("in the hook"));
    let write = || files.write(&path("a.bin"), b"x", &options);
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(write)).is_err());
    files.before_write(|_| Ok(()));
    files.write(&path("a.bin"), b"x", &options).unwrap();
}

#[test]
#[cfg(unix)]
fn new_project_files_refuse_linked_parents_at_staging_and_publication() {
    use std::os::unix::fs::symlink;
    let folder = empty();
    folder.put("outside/sentinel", "untouched");
    folder.put("project/map/real/old.bin", "old");
    let files = open(&folder);
    let outside = folder.path("outside");
    symlink(&outside, folder.path("project/map/link")).unwrap();
    assert!(files.write_new(&path("MAP/LINK/new.bin"), b"new").is_err());
    assert!(files.stage_new(&path("map/link/sub/new.bin"), b"new").is_err());
    let staged = files.stage_new(&path("map/real/new.bin"), b"new").unwrap();
    let original = folder.path("project/map/real");
    fs::rename(&original, folder.path("project/map/moved")).unwrap();
    symlink(&outside, &original).unwrap();
    assert!(staged.commit().is_err());
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 1);
    assert_eq!(folder.text("outside/sentinel").as_deref(), Some("untouched"));
}

#[test]
fn create_only_saves_keep_the_first_file_including_a_plain_twin_or_a_racing_creator() {
    let folder = empty();
    folder.put("game/a.bin", "game");
    folder.put("project/b.bin", "plain");
    let files = open_with(&folder, ProjectType::DES, true).0;
    let target = path("c.bin");
    let reservation = files.reserve(&[target.clone(), path("a.bin"), path("b.bin.dcx")]);
    reservation.run(|| {
        files.write_new(&target, b"first").unwrap();
        for name in ["A.bin", "B.BIN.dcx", "C.bin"] {
            assert_eq!(files.write_new(&path(name), b"second").unwrap_err().code, ErrorCode::Conflict);
        }
    });
    drop(reservation);
    assert_eq!(folder.text("project/c.bin").as_deref(), Some("first"));
    assert_eq!(folder.text("project/b.bin").as_deref(), Some("plain"));
    let other = folder.path("project/d.bin");
    files.before_write(move |_| {
        fs::write(&other, b"created during save")?;
        Ok(())
    });
    assert_eq!(files.write_new(&path("d.bin"), b"stale").unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(folder.text("project/d.bin").as_deref(), Some("created during save"));
}

#[test]
fn readers_wait_for_a_reserved_file() {
    let folder = empty();
    folder.put("project/a.bin", "old");
    folder.put("project/b.bin", "b");
    let files = open(&folder);
    // Two projects can have the same folder
    let other = open(&folder);
    let reservation = files.reserve(&[path("A.bin"), path("new.bin")]);
    let (sender, receiver) = mpsc::channel();
    let is_written = Arc::new(AtomicBool::new(false));
    for name in ["a.bin", "new.bin"] {
        let (other, sender, is_written) = (other.clone(), sender.clone(), is_written.clone());
        std::thread::spawn(move || {
            assert!(other.fs().exists(&path(name)));
            assert!(is_written.load(Relaxed));
            sender.send(read(other.fs(), name)).unwrap();
        });
    }
    assert_eq!(read(other.fs(), "b.bin").unwrap(), "b", "others don't wait");
    assert!(receiver.recv_timeout(Duration::from_millis(100)).is_err());

    let worker = std::thread::spawn(move || {
        reservation.run(|| {
            assert_eq!(read(files.fs(), "a.bin").unwrap(), "old");
            files.write(&path("a.bin"), b"new", &WriteOptions::default()).unwrap();
            files.write(&path("new.bin"), b"new", &WriteOptions::default()).unwrap();
        });
        is_written.store(true, Relaxed);
        drop(reservation);
    });
    for _ in 0..2 {
        assert_eq!(receiver.recv_timeout(Duration::from_secs(10)).unwrap().unwrap(), "new");
    }
    worker.join().unwrap();
}

#[test]
fn a_save_does_not_wait_for_another_ones_file() {
    let folder = empty();
    let files = open(&folder);
    let (first, second) = (files.reserve(&[path("a.bin")]), files.reserve(&[path("b.bin")]));
    let error = first.run(|| files.write(&path("b.bin"), b"x", &WriteOptions::default())).unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    drop(second);
    first.run(|| files.write(&path("b.bin"), b"x", &WriteOptions::default())).unwrap();
}

#[test]
fn many_writers_of_one_file() {
    let folder = empty();
    let files = open(&folder);
    let texts: Vec<String> = (0..8).map(|i| i.to_string().repeat(100_000)).collect();
    std::thread::scope(|scope| {
        for text in &texts {
            let files = files.clone();
            scope.spawn(move || {
                for _ in 0..5 {
                    files.write(&path("a.bin"), text.as_bytes(), &WriteOptions { prev: true, backup: true }).unwrap();
                    let read = files.fs().read(&path("a.bin")).unwrap();
                    assert!(read.len() == 100_000 && read.iter().all(|byte| *byte == read[0]));
                }
            });
        }
    });
    assert_eq!(folder.tree("project/.backup").len(), 39);
    assert_eq!(folder.names("project").iter().filter(|name| !name.starts_with(".backup")).count(), 2);
}

#[test]
fn redirected_writes_leave_the_project_as_it_is() {
    let folder = empty();
    folder.put("project/map/a.bin", "1");
    folder.put("project/map/b.bin", "2");
    let files = open(&folder);
    let kept = files.clone();
    files.before_write(|_| Err(AppError::refused("not after a crash")));
    let before = folder.tree("project");
    files.redirect_writes(&folder.path("recovery/now")).unwrap();

    assert_eq!(read(files.fs(), "map/a.bin").unwrap(), "1");
    let options = WriteOptions { prev: true, backup: true };
    kept.write(&path("map/a.bin"), b"9", &options).unwrap();
    kept.write(&path("map/a.bin"), b"8", &options).unwrap();
    kept.write_pair((&path("map/c.bhd"), b"h"), (&path("map/c.bdt"), b"d"), &options).unwrap();
    assert_eq!(read(files.fs(), "map/a.bin").unwrap(), "8");
    assert_eq!(read(files.fs(), "map/b.bin").unwrap(), "2");
    assert_eq!(files.fs().list(&path("map")).unwrap().len(), 4);
    assert_eq!(files.remove(&path("map/b.bin")).unwrap(), None);
    assert_eq!(folder.tree("project"), before);
    assert_eq!(folder.names("recovery/now"), ["map/a.bin", "map/c.bdt", "map/c.bhd"]);
}

#[test]
fn removed_files_are_kept_in_the_backup_folder() {
    let folder = empty();
    folder.put("game/map/a.bin", "game");
    folder.put("project/map/a.bin", "plain");
    folder.put("project/map/a.bin.dcx", "mod");
    let (files, _) = open_with(&folder, ProjectType::DES, false);
    let backup = files.remove(&path("/map/A.bin.dcx")).unwrap().unwrap();
    assert_eq!(fs::read(&backup).unwrap(), b"mod");
    let name = backup.strip_prefix(folder.path("project/.backup")).unwrap().to_str().unwrap().replace('\\', "/");
    assert!(name.ends_with("_deleted/map/a.bin.dcx"), "{name}");
    assert_eq!(folder.names("project").len(), 2, "with its plain copy");
    assert_eq!(read(files.fs(), "/map/a.bin").unwrap(), "game");
    assert_eq!(files.remove(&path("/map/a.bin")).unwrap(), None);
}

#[test]
fn a_status_follows_writes_and_removals() {
    let folder = empty();
    folder.put("game/a.bin", "game");
    let files = open(&folder);
    assert_eq!(status(&files, "a.bin"), VanillaStatus::Unchanged);
    let version = files.status_version();
    files.write(&path("A.bin"), b"mod", &WriteOptions::default()).unwrap();
    assert_eq!(status(&files, "a.bin"), VanillaStatus::Modified);
    assert_ne!(files.status_version(), version);
    files.write(&path("a.bin"), b"game", &WriteOptions::default()).unwrap();
    assert_eq!(status(&files, "a.bin"), VanillaStatus::Unchanged);
    files.write(&path("sub/x.bin"), b"game", &WriteOptions::default()).unwrap();
    assert_eq!(status(&files, "sub/x.bin"), VanillaStatus::Added);
    files.remove(&path("sub/x.bin")).unwrap();
    assert_eq!(files.status(&path("sub/x.bin")), VanillaStatus::None);

    files.status_against(&path("sub/y.bin"), &path("a.bin"));
    assert_eq!(files.status_against(&path("sub/y.bin"), &path("a.bin")), VanillaStatus::Unchanged);
}

#[test]
fn a_project_opened_during_saves_leaves_them_alone() {
    struct Finish<'a>(&'a AtomicBool);
    impl Drop for Finish<'_> {
        fn drop(&mut self) {
            self.0.store(true, Relaxed);
        }
    }
    let folder = empty();
    let files = open(&folder);
    let is_done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        // Even a failed assertion in the writer must let the readers stop.
        let _finish = Finish(&is_done);
        for _ in 0..3 {
            scope.spawn(|| {
                while !is_done.load(Relaxed) {
                    let (_, warnings) = open_with(&folder, ProjectType::BB, false);
                    assert_eq!(warnings, []);
                }
            });
        }
        for n in 0..150 {
            let text = n.to_string();
            let pair = |name| (path(name), text.as_bytes());
            let ((header, a), (data, b)) = (pair("a.bhd"), pair("a.bdt"));
            files.write_pair((&header, a), (&data, b), &WriteOptions::default()).unwrap();
            assert_eq!((read(files.fs(), "a.bhd"), read(files.fs(), "a.bdt")), (Some(text.clone()), Some(text)));
        }
    });
    assert_eq!(folder.names("project"), ["a.bdt", "a.bdt.prev", "a.bhd", "a.bhd.prev"]);
}
