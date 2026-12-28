use super::*;

const GOLDEN: &str = include_str!("../../../../../../src/Smithbox.Tests/Golden/ProjectFileLocator.golden.txt");

/// The names of the C# fields, in the order of [`FileKind`].
const FIELDS: [&str; 43] = [
    "MapFiles",
    "MapPieceFiles",
    "ChrFiles",
    "AssetFiles",
    "PartFiles",
    "CollisionFiles",
    "LightFiles",
    "DS2_LightFiles",
    "NavmeshFiles",
    "NavVolumeFiles",
    "MapLimitFiles",
    "MultiPlayerWallFiles",
    "FogVolumeFiles",
    "IrradianceVolumeFiles",
    "EnvMapTextureFiles",
    "BreakFiles",
    "AutoInvadeFiles",
    "LightAtlasFiles",
    "LightProbeFiles",
    "EntryFileListFiles",
    "LoadListFiles",
    "PartsTokenIdListFiles",
    "AiThreadInfoFiles",
    "GparamFiles",
    "SfxFiles",
    "TextFiles",
    "MTD_Files",
    "MATBIN_Files",
    "TextureFiles",
    "TexturePackedFiles",
    "ShoeboxFiles",
    "MovieFiles",
    "TimeActFiles",
    "HavokAnimationFiles",
    "HavokBehaviorFiles",
    "HavokCharacterFiles",
    "HavokCollisionFiles",
    "HavokCutsceneFiles",
    "HavokNavmeshFiles",
    "HavokRumbleFiles",
    "HavokPartFiles",
    "HavokAssetFiles",
    "HavokScriptFiles",
];

fn entry(archive: &str, path: &str) -> FileEntry {
    let (stem, extension) = path.rsplit('/').next().unwrap().rsplit_once('.').unwrap();
    FileData {
        path: VfsPath::new(path).unwrap(),
        name: stem.to_owned(),
        extension: extension.into(),
        archive: archive.into(),
        is_added: false,
    }
    .into()
}

#[test]
fn every_file_is_in_the_lists_of_the_golden_file() {
    let mut games = 0;
    for section in GOLDEN.trim_start_matches('\u{feff}').split("## ").skip(1) {
        let mut lines = section.lines();
        let game: ProjectType = lines.next().unwrap().parse().unwrap();
        let expected: Vec<(FileEntry, &str)> = lines
            .clone()
            .filter_map(|line| line.split_once(" =>"))
            .map(|(file, lists)| (file.split_once(':').unwrap(), lists))
            .map(|((archive, path), lists)| (entry(archive, path), lists.trim()))
            .collect();

        let mut locator = Locator::new(game, expected.iter().map(|(entry, _)| entry.clone()).collect(), Vec::new());
        Arc::make_mut(&mut locator.0).sort_into_kinds();
        for (entry, lists) in &expected {
            let is_in = |kind: &&FileKind| locator.list(**kind).iter().any(|other| Arc::ptr_eq(&other.0, &entry.0));
            let mut found: Vec<_> = FileKind::ALL.iter().filter(is_in).map(|kind| FIELDS[*kind as usize]).collect();
            found.sort_unstable();
            assert_eq!(found.join(", "), *lists, "{game}: {}:{}", entry.archive, entry.path);
        }
        let order: Vec<_> = locator.list(FileKind::Texts).iter().map(|entry| entry.name.as_str()).collect();
        let expected = lines.find_map(|line| line.strip_prefix("text order:")).unwrap();
        assert_eq!(order.join(", "), expected.trim(), "{game}");
        games += 1;
    }
    assert_eq!(games, 13);
}

#[test]
fn files_of_dark_souls_take_the_names_they_have_unpacked() {
    let listed = |path, is_valid| {
        let FileData { path, name, extension, archive, is_added } = Arc::into_inner(entry("", path).0).unwrap();
        Listed { data: FileData { path, name, extension, archive, is_added }, is_valid }
    };
    let mut entries = [
        listed("/chr/c1000.chrbnd.dcx", false),
        listed("/chr/c1200.chrbnd.dcx", true),
        listed("/chr/c1300.chrbnd.dcx", false),
        listed("/menu/a.drb", false),
    ];
    let files = ["/chr/c1000.chrbnd", "/chr/c1200.chrbnd.dcx", "/chr/c1200.chrbnd", "/menu/a.drb"];
    use_unpacked_names(&mut entries, |path| files.contains(&path.as_str()));
    let found: Vec<_> = entries.iter().map(|entry| (entry.data.path.as_str(), entry.is_valid)).collect();
    assert_eq!(
        found,
        [
            ("/chr/c1000.chrbnd", true),
            ("/chr/c1200.chrbnd.dcx", true),
            ("/chr/c1300.chrbnd.dcx", false),
            ("/menu/a.drb", true)
        ]
    );
}

#[test]
fn reopening_reuses_only_the_unchanged_game_dictionary() {
    let cache = Mutex::new(Vec::new());
    let dictionary = r#"{"Entries":[
        {"Filename":"z","Path":"/chr/z.bnd","Validated":true},
        {"Filename":"a","Path":"/chr/a.bnd","Validated":true},
        {"Filename":"x","Path":"/chr/x.bnd","Validated":false}
    ]}"#;
    let load = |text: &str, game, scan| Indexed::load(&cache, text.as_bytes().to_vec(), game, scan, |_| unreachable!());
    let mut first = load(dictionary, ProjectType::ER, true).unwrap();
    assert_eq!(first.files()[0].name, "a");
    assert_eq!(first.unvalidated()[0].name, "x");
    let again = load(dictionary, ProjectType::ER, true).unwrap();
    assert!(Arc::ptr_eq(&first.0, &again.0));
    first.remove(&VfsPath::new("/chr/z.bnd").unwrap());
    first.add(vec![entry("project", "/chr/m.bnd")]);
    let next = load(dictionary, ProjectType::ER, true).unwrap();
    assert_eq!(next.files()[1].name, "z");
    assert!(next.find(&VfsPath::new("/chr/m.bnd").unwrap()).is_none());
    let unsorted = load(dictionary, ProjectType::ER, false).unwrap();
    assert_eq!(unsorted.files()[0].name, "z");
    let other = load(dictionary, ProjectType::DS3, false).unwrap();
    assert_eq!(other.0.project_type, ProjectType::DS3);
    let back = load(dictionary, ProjectType::ER, false).unwrap();
    assert!(Arc::ptr_eq(&unsorted.0, &back.0));
    load(dictionary, ProjectType::NR, false).unwrap();
    assert_eq!(cache.lock().len(), 2);
    assert!(!Arc::ptr_eq(&other.0, &load(dictionary, ProjectType::DS3, false).unwrap().0));
    let replaced = load(&dictionary.replace('z', "b"), ProjectType::DS3, false).unwrap();
    assert_eq!(replaced.files()[0].name, "b");
    assert!(load("{", ProjectType::DS3, false).is_err());
}

#[test]
fn the_same_dictionary_can_match_different_dark_souls_installations() {
    let cache = Mutex::new(Vec::new());
    let bytes = br#"{"Entries":[{"Filename":"a","Path":"/chr/a.bnd.dcx","Validated":false}]}"#;
    let load = |plain| {
        Indexed::load(&cache, bytes.to_vec(), ProjectType::DS1, true, |path| plain && path.as_str() == "/chr/a.bnd")
            .unwrap()
    };
    let unpacked = load(true);
    assert_eq!(unpacked.files()[0].path.as_str(), "/chr/a.bnd");
    let missing = load(false);
    assert!(missing.files().is_empty());
    assert_eq!(missing.unvalidated()[0].path.as_str(), "/chr/a.bnd.dcx");
    assert!(cache.lock().is_empty());
}

#[test]
fn the_copy_in_full_detail_is_found_and_twins_go() {
    let files = ["sd", "data0", "sd"].map(|archive| entry(archive, "/chr/a.bnd")).to_vec();
    let locator = Locator::new(ProjectType::AC6, files, Vec::new());
    assert_eq!(locator.files().len(), 2);
    assert_eq!(&*locator.find(&VfsPath::new("/CHR/A.bnd").unwrap()).unwrap().archive, "data0");

    let files = ["/a/x.bin", "/a/X.bin.dcx", "/a/y.bin"].map(|path| entry("", path)).to_vec();
    let mut locator = Locator::new(ProjectType::DES, files, Vec::new());
    Arc::make_mut(&mut locator.0).remove_uncompressed_twins();
    let paths: Vec<_> = locator.files().iter().map(|entry| entry.path.as_str()).collect();
    assert_eq!(paths, ["/a/X.bin.dcx", "/a/y.bin"]);
    assert!(locator.find(&VfsPath::new("/a/x.bin").unwrap()).is_none());
}
