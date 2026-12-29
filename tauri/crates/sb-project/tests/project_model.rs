#[path = "project_model/backups.rs"]
mod backup_cleanup;
mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use common::TempFolder;
use sb_contract::{assert_bindings, Availability, Descriptor, ErrorCode, ProjectType};
use sb_project::project_model::names::{culture_order, is_safe_file_name, is_valid_file_name, pure_file_name};
use sb_project::project_model::{me3, *};
use sb_project::vfs::{english, Text, VfsPath, WriteOptions};
use sb_settings::settings::json::{self, Encoder};
use sb_settings::Settings;
use serde::Deserialize;
use serde_json::Value;

const ID: &str = "0f8fad5b-d9cb-469f-a165-70867728950e";

fn fixture(name: &str) -> String {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/project_model");
    fs::read_to_string(folder.join(name)).unwrap()
}

/// What the C# program wrote on Linux, as it would be here.
fn written(name: &str) -> String {
    fixture(name).replace('\n', json::NEWLINE)
}

fn load<T: for<'de> Deserialize<'de>>(name: &str) -> T {
    serde_json::from_str(&fixture(name)).unwrap()
}

fn games() -> impl Iterator<Item = ProjectType> {
    [ProjectType::Undefined].into_iter().chain(ProjectType::GAMES)
}

fn display(folder: &TempFolder, path: &str) -> String {
    folder.path(path).display().to_string()
}

/// The arguments show in the text.
fn keys() -> Text {
    Arc::new(|key, arguments| format!("{key} {}", arguments.join(" ")).trim_end().to_owned())
}

#[test]
fn bindings() {
    assert_bindings("sb-project/project_model", register);
}

#[test]
fn every_game_has_the_profile_of_the_reference() {
    let profiles: Vec<BTreeMap<String, Value>> = load("profiles.json");
    assert_eq!(profiles.len(), 14);
    for expected in profiles {
        let game = games().find(|game| game.folder() == expected["Game"]).unwrap();
        let profile = GameProfile::of(game);
        assert_eq!(profile.project_type, game);
        // C# calls it None, but every game has objects or assets
        let assets = match profile.asset_layout {
            AssetLayout::Objects => "None".to_owned(),
            layout => format!("{layout:?}"),
        };
        let found = serde_json::json!({
            "Game": game.folder(),
            "FileDictionary": profile.file_dictionary,
            "Ds2Layout": profile.ds2_layout,
            "LowDetailArchives": profile.low_detail_archives,
            "LooseMapPieces": profile.loose_map_pieces,
            "MapAreaFolders": profile.map_area_folders,
            "MapCollision": format!("{:?}", profile.map_collision),
            "Navmesh": format!("{:?}", profile.navmesh),
            "AssetLayout": assets,
            "AssetsPerMap": profile.assets_per_map,
        });
        assert_eq!(found, serde_json::to_value(expected).unwrap());
    }
}

#[test]
fn every_editor_has_the_games_of_the_reference() {
    let editors: BTreeMap<String, Vec<String>> = load("editors.json");
    assert_eq!(editors.len(), 23);
    for (editor, expected) in editors {
        let has = |game: &ProjectType| match editor.as_str() {
            "fx playback" => supports_fx_playback(*game),
            "bhv" => uses_bhv_behaviors(*game),
            "wwise" => uses_wwise(*game),
            editor => supports(editor, *game),
        };
        let mut found: Vec<_> = games().filter(has).map(|game| game.folder().to_owned()).collect();
        let mut expected = expected;
        found.sort();
        expected.sort();
        assert_eq!(found, expected, "{editor}");
    }
}

#[test]
fn an_editor_needs_its_switch_and_the_editor_it_builds_on() {
    let mut descriptor = Descriptor { project_type: ProjectType::ER, ..Descriptor::default() };
    assert_eq!(available("param", &descriptor), Availability::Off);
    assert_eq!(available("projectile", &descriptor), Availability::Needs { editor: "param" });
    descriptor.enable_param_editor = true;
    for editor in ["param", "projectile", "facegen", "project", "settings"] {
        assert_eq!(available(editor, &descriptor), Availability::Available, "{editor}");
    }
    descriptor.project_type = ProjectType::DB;
    assert_eq!(available("facegen", &descriptor), Availability::Unsupported);
    assert_eq!(available("nothing", &descriptor), Availability::Unsupported);
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Orders {
    culture: Vec<String>,
    natural: Vec<String>,
}

#[test]
fn texts_are_sorted_as_in_dotnet() {
    let orders: Orders = load("orders.json");
    for pair in orders.culture.windows(2) {
        assert!(culture_order(&pair[0], &pair[1]).is_le(), "{:?} is before {:?} in C#", pair[0], pair[1]);
        let keys = [names::culture_key(&pair[0]), names::culture_key(&pair[1])];
        assert_eq!(keys[0].cmp(&keys[1]), culture_order(&pair[0], &pair[1]));
    }
    for pair in orders.natural.windows(2) {
        assert!(names::natural_order(&pair[0], &pair[1]).is_le(), "{:?} is before {:?} in C#", pair[0], pair[1]);
    }
}

#[test]
fn names_that_windows_refuses_are_not_safe() {
    for name in ["a", "Zoë.json", "COM0", "CONSOLE", "a.CON", ".a"] {
        assert!(is_safe_file_name(name), "{name}");
    }
    for name in ["", " ", ".", "..", "a/b", r"a\b", "a:b", "a.", "a ", "con", "NUL.txt", "lpt9.a", "a\tb"] {
        assert!(!is_safe_file_name(name), "{name}");
    }
    assert!(
        is_valid_file_name("a b.c") && !is_valid_file_name("ë") && !is_valid_file_name("a?") && !is_valid_file_name("")
    );
    assert_eq!(pure_file_name("/map/m10.msb.dcx"), "m10");
    assert_eq!(pure_file_name(r"map\m10.msb"), "m10");
    assert_eq!(names::to_file_name("a/b: \"c\""), "a_b_ _c_");
}

/// As `Digests` in the generator.
fn digests<'a>(files: impl Iterator<Item = &'a FileEntry> + Clone) -> String {
    let mut lines: Vec<_> =
        files.clone().map(|file| format!("{}|{}|{}|{}", file.archive, file.path, file.name, file.extension)).collect();
    lines.sort();
    format!("{} {}", digest(files.map(|file| file.name.clone())), digest(lines))
}

fn digest(lines: impl IntoIterator<Item = String>) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mut count = 0;
    for line in lines {
        count += 1;
        for byte in line.bytes().chain(*b"\n") {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
        }
    }
    format!("{count} {hash:016x}")
}

// The same as in parity-app/Generators/CoreProjectModel.cs
const PROJECT_FILES: [&str; 24] = [
    "regulation.bin",
    "loose.txt",
    "map/m99_00_00_00/m99_00_00_00.mapbnd.dcx",
    "map/mapstudio/m99_00_00_00.msb.dcx",
    "map/mapstudio/m99_00_00_00.msb.dcx.bak",
    "map/mapstudio/m99_00_00_00.msb.dcx.prev",
    "map/mapstudio/m99_00_00_00.msb.dcx.temp",
    "chr/c9999.chrbnd.dcx",
    "chr/c9999.anibnd.dcx",
    "chr/c9999.CHRBND",
    "chr/new/c9998.chrbnd.dcx",
    "asset/aeg/aeg999/aeg999_001.geombnd.dcx",
    "other/notes",
    "other/x.dcx",
    "other/.hidden",
    "msg/engus/item_dlc01.msgbnd.dcx",
    "msg/engus/zz_dlc02.msgbnd.dcx",
    "msg/zztest/menu.msgbnd.dcx",
    ".smithbox/Project/x.json",
    ".git/objects/a.bin",
    "obj/.cache/o9999.objbnd",
    "parts/zz_m_9999.partsbnd.dcx",
    "sfx/zz.ffxbnd.dcx",
    "event/zz.emevd.dcx",
];
const GAME_FILES: [&str; 6] = [
    "chr/c1000.chrbnd",
    "chr/c1200.chrbnd.dcx",
    "chr/c1200.chrbnd",
    "map/MapStudio/m10_00_00_00.msb",
    "param/GameParam/GameParam.parambnd",
    "menu/menu.drb",
];

/// A project with a game.
fn project(game: ProjectType) -> (TempFolder, Descriptor) {
    let folder = TempFolder::new();
    PROJECT_FILES.iter().for_each(|file| folder.put(&format!("project/{file}"), ""));
    GAME_FILES.iter().for_each(|file| folder.put(&format!("game/{file}"), ""));
    let descriptor = Descriptor {
        project_guid: ID.to_owned(),
        project_path: display(&folder, "project"),
        data_path: display(&folder, "game"),
        project_type: game,
        ..new_descriptor()
    };
    (folder, descriptor)
}

fn open(descriptor: &Descriptor, settings: &Settings) -> ProjectModel {
    let (model, warnings) = ProjectModel::open(descriptor, settings, &keys(), |_| Ok(())).unwrap();
    assert_eq!(warnings, []);
    model
}

fn settings(mode: &str) -> Settings {
    let mut settings = Settings::default();
    settings.project.Project_Scan_Directory_For_Additions = mode != "off";
    settings.project.Project_Scan_Directory_Strict_Mode = mode == "strict";
    // Reading them takes time, and they have their own test
    settings.project.Project_Alias_Editor_Use_Base_Source = false;
    settings
}

#[test]
fn the_lists_of_every_game_are_those_of_the_reference() {
    const FIELDS: [(FileKind, &str); 43] = [
        (FileKind::Maps, "MapFiles"),
        (FileKind::MapPieces, "MapPieceFiles"),
        (FileKind::Characters, "ChrFiles"),
        (FileKind::Assets, "AssetFiles"),
        (FileKind::Parts, "PartFiles"),
        (FileKind::Collisions, "CollisionFiles"),
        (FileKind::Lights, "LightFiles"),
        (FileKind::Ds2Lights, "DS2_LightFiles"),
        (FileKind::Navmeshes, "NavmeshFiles"),
        (FileKind::NavVolumes, "NavVolumeFiles"),
        (FileKind::MapLimits, "MapLimitFiles"),
        (FileKind::MultiplayerWalls, "MultiPlayerWallFiles"),
        (FileKind::FogVolumes, "FogVolumeFiles"),
        (FileKind::IrradianceVolumes, "IrradianceVolumeFiles"),
        (FileKind::EnvMapTextures, "EnvMapTextureFiles"),
        (FileKind::BreakData, "BreakFiles"),
        (FileKind::AutoInvadePoints, "AutoInvadeFiles"),
        (FileKind::LightAtlases, "LightAtlasFiles"),
        (FileKind::LightProbes, "LightProbeFiles"),
        (FileKind::EntryFileLists, "EntryFileListFiles"),
        (FileKind::LoadLists, "LoadListFiles"),
        (FileKind::PartsTokenIdLists, "PartsTokenIdListFiles"),
        (FileKind::AiThreadInfos, "AiThreadInfoFiles"),
        (FileKind::Gparams, "GparamFiles"),
        (FileKind::Effects, "SfxFiles"),
        (FileKind::Texts, "TextFiles"),
        (FileKind::Mtds, "MTD_Files"),
        (FileKind::Matbins, "MATBIN_Files"),
        (FileKind::Textures, "TextureFiles"),
        (FileKind::PackedTextures, "TexturePackedFiles"),
        (FileKind::Shoeboxes, "ShoeboxFiles"),
        (FileKind::Movies, "MovieFiles"),
        (FileKind::TimeActs, "TimeActFiles"),
        (FileKind::HavokAnimations, "HavokAnimationFiles"),
        (FileKind::HavokBehaviors, "HavokBehaviorFiles"),
        (FileKind::HavokCharacters, "HavokCharacterFiles"),
        (FileKind::HavokCollisions, "HavokCollisionFiles"),
        (FileKind::HavokCutscenes, "HavokCutsceneFiles"),
        (FileKind::HavokNavmeshes, "HavokNavmeshFiles"),
        (FileKind::HavokRumbles, "HavokRumbleFiles"),
        (FileKind::HavokParts, "HavokPartFiles"),
        (FileKind::HavokAssets, "HavokAssetFiles"),
        (FileKind::HavokScripts, "HavokScriptFiles"),
    ];
    let expected: BTreeMap<String, BTreeMap<String, String>> = load("lists.json");
    assert_eq!(expected.len(), 39);
    for (name, expected) in expected {
        let (game, mode) = name.split_once(' ').unwrap();
        let (_folder, descriptor) = project(game.parse().unwrap());
        let locator = open(&descriptor, &settings(mode)).locator;

        let mut found: BTreeMap<String, String> =
            FIELDS.iter().map(|(kind, field)| ((*field).to_owned(), digests(locator.list(*kind).iter()))).collect();
        found.insert("FileDictionary".to_owned(), digests(locator.files().iter()));
        found.insert("UnvalidatedFileDictionary".to_owned(), digests(locator.unvalidated().iter()));
        assert_eq!(found, expected, "{name}");
    }
}

#[test]
fn projects_of_one_game_keep_separate_additions_aliases_and_scan_modes() {
    let (first, a) = project(ProjectType::DS3);
    let (second, b) = project(ProjectType::DS3);
    let alias = "project/.smithbox/Assets/Aliases/Characters.json";
    first.put(alias, r#"[{"ID":"c0000","Name":"First"}]"#);
    second.put(alias, r#"[{"ID":"c0000","Name":"Second"}]"#);
    first.put("project/map/mapstudio/c0000.msb.dcx", "");
    let added = VfsPath::new("/map/mapstudio/c0000.msb.dcx").unwrap();
    let known = VfsPath::new("/chr/c0000.chrbnd.dcx").unwrap();
    let loose = VfsPath::new("/outside-the-dictionary/x.dcx").unwrap();
    first.put("project/outside-the-dictionary/x.dcx", "");
    second.put("project/outside-the-dictionary/x.dcx", "");

    let mut one = open(&a, &settings("scan"));
    assert_eq!(one.aliases.name(AliasType::Characters, "c0000"), Some("First"));
    assert!(one.locator.find(&loose).is_some());
    let files = one.locator.files();
    let position = |path: &VfsPath| files.iter().position(|file| file.path == *path).unwrap();
    assert!(position(&known) < position(&added));
    one.locator.remove(&known);
    let two = open(&b, &settings("strict"));
    assert_eq!(two.aliases.name(AliasType::Characters, "c0000"), Some("Second"));
    assert!(two.locator.find(&loose).is_none());
    assert!(two.locator.find(&added).is_none());
    assert!(two.locator.find(&known).is_some());
    assert!(one.locator.find(&known).is_none());
}

#[test]
fn files_that_come_later_can_be_added() {
    let (folder, mut descriptor) = project(ProjectType::DB);
    // C# takes the files of a folder with this name for copies in low detail
    fs::rename(folder.path("project"), folder.path("misdeeds")).unwrap();
    descriptor.project_path = display(&folder, "misdeeds");
    let settings = settings("scan");
    let mut model = open(&descriptor, &settings);
    let find = |model: &ProjectModel| model.locator.find_new(&model.files, &settings.project, &keys());
    let maps = |model: &ProjectModel| -> Vec<String> {
        model.locator.list(FileKind::Maps).iter().map(|file| file.name.clone()).collect()
    };
    assert_eq!(maps(&model), ["m99_00_00_00"]);
    assert!(find(&model).0.is_empty());

    let before = model.clone();
    folder.put("misdeeds/Map/MapStudio/m98_00_00_00.msb.dcx", "");
    folder.put("misdeeds/map/mapstudio/m98_00_00_00.msb.dcx.old", "");
    folder.put("misdeeds/map/mapstudio/m98_00_00_00.msb.dcx.1.temp", "");
    let (new, warnings) = find(&model);
    assert_eq!((new.len(), warnings.len()), (1, 0));
    let ignores_case = cfg!(any(windows, target_os = "macos"));
    assert_eq!(new[0].folder(), if ignores_case { "/map/mapstudio" } else { "/Map/MapStudio" });
    assert_eq!(model.locator.add(new.clone()), 1);
    assert_eq!(model.locator.add(new), 0);
    assert_eq!(maps(&model), ["m99_00_00_00", "m98_00_00_00"]);
    assert!(model.locator.find(&VfsPath::new("/map/mapstudio/M98_00_00_00.msb.dcx").unwrap()).unwrap().is_added);
    assert_eq!(maps(&before), ["m99_00_00_00"]);
}

#[cfg(unix)]
#[test]
fn links_are_followed_but_not_in_circles() {
    let (folder, descriptor) = project(ProjectType::DB);
    folder.put("elsewhere/map/mapstudio/m97_00_00_00.msb.dcx", "");
    let link = |target: &str, path: &str| std::os::unix::fs::symlink(folder.path(target), folder.path(path)).unwrap();
    link("elsewhere", "project/map/linked");
    link("project", "project/chr/again");
    link("elsewhere", "elsewhere/map/again");
    link("nowhere", "project/chr/broken");
    let locator = open(&descriptor, &settings("scan")).locator;
    assert!(locator.find(&VfsPath::new("/map/linked/map/mapstudio/m97_00_00_00.msb.dcx").unwrap()).is_some());
    assert!(locator.files().iter().all(|file| !file.path.as_str().contains("again")));
}

#[test]
fn a_project_without_its_folders_is_not_opened() {
    let (folder, descriptor) = project(ProjectType::DB);
    let error = |descriptor: &Descriptor| {
        ProjectModel::open(descriptor, &Settings::default(), &keys(), |_| Ok(())).err().unwrap()
    };
    let missing = display(&folder, "missing");
    let no_game = error(&Descriptor { data_path: missing.clone(), ..descriptor.clone() });
    assert_eq!(no_game.message, format!("PROJECT_Setup_Failed_Init_Bad_Data_Path {missing}"));
    assert_eq!(no_game.code, ErrorCode::Io);
    assert_eq!(error(&Descriptor { project_path: String::new(), ..descriptor.clone() }).code, ErrorCode::Io);
    let undefined = Descriptor { project_type: ProjectType::Undefined, ..descriptor.clone() };
    assert_eq!(error(&undefined).code, ErrorCode::Invalid);

    let stopped = ProjectModel::open(&descriptor, &Settings::default(), &keys(), |step| match step {
        Step::Scan => Err(sb_contract::AppError::cancelled()),
        _ => Ok(()),
    });
    assert_eq!(stopped.err().unwrap().code, ErrorCode::Cancelled);
}

#[test]
fn aliases_are_those_of_the_reference() {
    let expected: BTreeMap<String, BTreeMap<String, String>> = load("aliases.json");
    let settings = Settings { project: Default::default(), ..settings("off") };
    for (name, expected) in expected {
        let (game, lookups) = name.split_once(' ').map_or((name.as_str(), false), |(game, _)| (game, true));
        let game: ProjectType = game.parse().unwrap();
        let (folder, descriptor) = project(game);
        folder.put("project/.smithbox/Assets/Aliases/Characters.json", fixture("aliases/Characters.json"));
        folder.put("project/.smithbox/Assets/Aliases/Movies.json", "null");
        let aliases = open(&descriptor, &settings).aliases;

        if lookups {
            for (lookup, expected) in expected {
                let mut parts = lookup.splitn(2, ' ');
                let (kind, name) = (parts.next().unwrap(), parts.next().unwrap());
                let found = match kind {
                    "character" => aliases.name(AliasType::Characters, name),
                    "map" => aliases.name(AliasType::MapNames, name),
                    "gparam" => aliases.gparam(game, name),
                    _ => {
                        let (character, name) = name.split_once(' ').unwrap();
                        aliases.animation(Some(character).filter(|character| !character.is_empty()), name)
                    }
                };
                assert_eq!(found.unwrap_or_default(), expected, "{game}: {lookup}");
            }
            continue;
        }
        let found: BTreeMap<String, String> = aliases
            .types()
            .map(|alias_type| {
                let line = |alias: &AliasEntry| {
                    format!("{}|{}|{}|{}", alias.id, alias.name, alias.description, alias.tags.join(","))
                };
                (alias_type.name().to_owned(), digest(aliases.list(alias_type).iter().map(line)))
            })
            .collect();
        assert_eq!(found, expected, "{game}");
    }
}

#[test]
fn an_alias_file_that_is_broken_is_kept() {
    let (folder, descriptor) = project(ProjectType::ER);
    let path = "project/.smithbox/Assets/Aliases/Parts.json";
    let copy = format!("{path}.bak");
    let load = || {
        let (model, warnings) = ProjectModel::open(&descriptor, &Settings::default(), &keys(), |_| Ok(())).unwrap();
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].message.starts_with("PROJECT_Data_Deseralize_Alias_FAIL"));
        assert!(!model.aliases.list(AliasType::Parts).is_empty());
        assert!(!model.aliases.is_protected(AliasType::Parts));
    };
    folder.put(path, "[{\"ID\":\"mine\"");
    load();
    load();
    assert_eq!(folder.text(&copy).unwrap(), "[{\"ID\":\"mine\"");
    assert_eq!(folder.text(&format!("{copy}.prev")), None);
    folder.put(path, "broken again");
    load();
    assert_eq!(folder.text(&copy).unwrap(), "broken again");
    assert_eq!(folder.text(&format!("{copy}.prev")).unwrap(), "[{\"ID\":\"mine\"");
}

/// Only a name long enough to begin with a map stands for one.
#[test]
fn short_names_of_graphics_params_stand_for_no_map() {
    let (folder, descriptor) = project(ProjectType::ER);
    folder.put(
        "project/.smithbox/Assets/Aliases/Gparams.json",
        r#"[{"ID":"m99","Name":"Short"},{"ID":"m99_99","Name":"Map"}]"#,
    );
    let aliases = open(&descriptor, &Settings::default()).aliases;
    let found = ["m99", "s99", "s99_99_0000"].map(|name| aliases.gparam(ProjectType::ER, name));
    assert_eq!(found, [Some("Short"), None, Some("Map")]);
}

#[test]
fn textures_have_the_names_of_their_models() {
    let (_folder, descriptor) = project(ProjectType::ER);
    let aliases = open(&descriptor, &Settings::default()).aliases;
    let rennala = aliases.name(AliasType::Characters, "c2030");
    assert!(rennala.is_some());
    assert_eq!(aliases.texture_container(TextureOwner::Character, "c2030_h"), rennala);
    assert_eq!(aliases.texture_container(TextureOwner::Character, "c2030_l"), rennala);
    let asset =
        aliases.list(AliasType::Assets).iter().find(|alias| alias.id.starts_with("aeg") && !alias.name.is_empty());
    let asset = asset.unwrap();
    let file = format!("{}_l", asset.id.replace("aeg", "aet"));
    assert_eq!(aliases.texture_container(TextureOwner::Asset, &file), Some(asset.name.as_str()));
}

#[test]
fn project_files_are_written_as_in_the_reference() {
    let folder = TempFolder::new();
    let descriptors = Descriptors::in_folder(folder.path("Projects"));
    assert_eq!(descriptors.load(&keys()), (vec![], vec![]));

    for name in ["default", "full"] {
        let file = format!("Projects/{ID}.json");
        let expected = written(&format!("descriptors/{name}.json"));
        folder.put(&file, &expected);
        let (found, warnings) = descriptors.load(&keys());
        assert_eq!((found.len(), warnings), (1, vec![]));
        fs::remove_file(folder.path(&file)).unwrap();
        descriptors.save(&found[0]).unwrap();
        assert_eq!(folder.text(&file).unwrap(), expected, "{name}");
    }
}

#[test]
fn a_project_file_that_was_not_read_before_gets_every_change() {
    let folder = TempFolder::new();
    let file = format!("Projects/{ID}.json");
    folder.put(&file, written("descriptors/full.json"));
    let read = || Descriptors::in_folder(folder.path("Projects")).load(&keys()).0.remove(0);

    let mut descriptor = read();
    assert_ne!(descriptor.folder_tag, Descriptor::default().folder_tag);
    descriptor.folder_tag = Descriptor::default().folder_tag;
    Descriptors::in_folder(folder.path("Projects")).save(&descriptor).unwrap();
    assert_eq!(read(), descriptor);
}

#[test]
fn only_what_changed_is_written_to_a_project_file() {
    let folder = TempFolder::new();
    let descriptors = Descriptors::in_folder(folder.path("Projects"));
    let file = format!("Projects/{ID}.json");
    let original = written("descriptors/full.json");
    folder.put(&file, &original);
    let mut descriptor = descriptors.load(&keys()).0.remove(0);

    // The other program, a newer one, writes meanwhile
    let end = format!("{}}}", json::NEWLINE);
    let theirs = original
        .replace("\"FolderTag\": \"a\\u002Bb\"", "\"FolderTag\": \"theirs\"")
        .replace(&end, &format!(",{}  \"New\": 1.50{end}", json::NEWLINE));
    assert_ne!(theirs, original);
    folder.put(&file, &theirs);
    descriptors.save(&descriptor).unwrap();
    assert_eq!(folder.text(&file).unwrap(), theirs);

    descriptor.auto_select = false;
    descriptors.save(&descriptor).unwrap();
    let ours = folder.text(&file).unwrap();
    let read: Value = serde_json::from_str(&ours).unwrap();
    assert_eq!((&read["AutoSelect"], &read["FolderTag"]), (&false.into(), &"theirs".into()));
    assert!(ours.contains("1.50"));

    // Something broke it. It is kept
    folder.put(&file, "{");
    descriptors.save(&descriptor).unwrap();
    assert_eq!(folder.text(&format!("{file}.bak")).unwrap(), "{");
    assert!(folder.text(&file).unwrap().contains("NpcParam"));

    descriptors.remove(ID).unwrap();
    descriptors.remove(ID).unwrap();
    assert_eq!(folder.names("Projects"), [format!("{ID}.json.bak")]);
}

#[test]
fn a_project_file_that_cannot_be_used_is_left_alone() {
    let folder = TempFolder::new();
    let descriptors = Descriptors::in_folder(folder.path("Projects"));
    let good = written("descriptors/default.json");
    folder.put("Projects/a copy.json", good.replace("\"ProjectName\": \"\"", "\"ProjectName\": \"copy\""));
    folder.put(&format!("Projects/{ID}.json"), &good);
    folder.put("Projects/broken.json", "{");
    folder.put("Projects/newer.json", good.replace("\"ProjectType\": 2", "\"ProjectType\": 99"));
    folder.put("Projects/outside.json", good.replace(ID, "../../../../../../../../../outside/abcdef"));
    let before = folder.tree("Projects");

    let (found, warnings) = descriptors.load(&keys());
    let names: Vec<_> = found.iter().map(|found| found.project_name.as_str()).collect();
    assert_eq!(names, [""]);
    let warned: Vec<_> = warnings.iter().map(|warning| warning.message.rsplit(['/', '\\']).next().unwrap()).collect();
    assert_eq!(warned, ["a copy.json", "broken.json", "newer.json", "outside.json"]);

    descriptors.save(&found[0]).unwrap();
    assert_eq!(folder.tree("Projects"), before);
    let outside = Descriptor { project_guid: "../outside".to_owned(), ..Descriptor::default() };
    assert_eq!(descriptors.save(&outside).unwrap_err().code, ErrorCode::Invalid);
    assert_eq!(descriptors.remove("../outside").unwrap_err().code, ErrorCode::Invalid);
}

#[test]
fn a_new_project_gets_an_id_and_a_file_for_other_tools() {
    for (name, game) in [("er", ProjectType::ER), ("ds2s", ProjectType::DS2S), ("ds3", ProjectType::DS3)] {
        let folder = TempFolder::new();
        fs::create_dir_all(folder.path("mod")).unwrap();
        let descriptors = Descriptors::in_folder(folder.path("Projects"));
        let template = Descriptor {
            project_name: " Zoë ".to_owned(),
            project_path: display(&folder, "mod"),
            data_path: "/game".to_owned(),
            project_type: game,
            ..new_descriptor()
        };
        let create = || descriptors.create(&template, &Settings::default(), &keys()).unwrap();
        let (created, warnings) = create();
        assert_eq!((created.project_name.as_str(), warnings), ("Zoë", vec![]));
        assert_ne!(created.project_guid, template.project_guid);
        assert_eq!(folder.text("mod/project.json").unwrap(), written(&format!("descriptors/project-{name}.json")));
        assert_eq!(descriptors.load(&keys()).0, [created]);

        // One that is there stays
        folder.put("mod/project.json", "theirs");
        create();
        assert_eq!(folder.text("mod/project.json").unwrap(), "theirs");
        assert_eq!(folder.names("Projects").len(), 2);
    }
}

#[test]
fn projects_of_older_versions_are_imported() {
    let folder = TempFolder::new();
    for name in ["pairs", "lists"] {
        folder.put("mod/project.json", fixture(&format!("descriptors/import-{name}.json")));
        let mut imported = import_legacy(&folder.path("mod/project.json")).unwrap();
        assert_eq!(imported.project_path, display(&folder, "mod"));
        assert_ne!(imported.project_guid, Descriptor::default().project_guid);
        imported.project_guid = ID.to_owned();
        imported.project_path.clear();
        let text = json::to_string(&imported, Encoder::Default).unwrap();
        assert_eq!(text, written(&format!("descriptors/imported-{name}.json")), "{name}");
    }
    for broken in ["", "null", "{\"GameType\": 99}"] {
        folder.put("mod/project.json", broken);
        assert_eq!(import_legacy(&folder.path("mod/project.json")).unwrap_err().code, ErrorCode::Invalid);
    }
    assert_eq!(import_legacy(&folder.path("mod/none.json")).unwrap_err().code, ErrorCode::Io);
}

#[test]
fn the_form_changes_only_what_it_shows() {
    let original: Descriptor = json::from_str(&fixture("descriptors/full.json")).unwrap();
    let mut edited = Descriptor { project_name: format!("{} ", original.project_name), ..original.clone() };
    assert!(has_same_configuration(&original, &edited));
    edited.pinned_params.clear();
    edited.auto_select = false;
    edited.project_type = ProjectType::DS3;
    assert!(has_same_configuration(&original, &edited));
    edited.enable_lua_editor = false;
    edited.folder_tag = "other".to_owned();
    assert!(!has_same_configuration(&original, &edited));
    let mut changed = original.clone();
    apply_configuration(&mut changed, &edited);
    assert_eq!(changed, Descriptor { enable_lua_editor: false, folder_tag: "other".to_owned(), ..original });
}

#[test]
fn the_form_says_what_is_wrong() {
    let problems = |descriptor: &Descriptor, is_new, others: &[Descriptor]| -> Vec<(Field, bool, &'static str)> {
        let problems = validate(&Draft { descriptor, is_new, others });
        problems.into_iter().map(|problem| (problem.field, problem.is_warning, problem.key)).collect()
    };
    assert_eq!(
        problems(&new_descriptor(), true, &[]),
        [
            (Field::Game, false, "PROJECT_Field_Type_Missing"),
            (Field::DataPath, false, "PROJECT_Field_Data_Path_Missing"),
            (Field::Name, false, "PROJECT_Field_Name_Missing"),
            (Field::ProjectPath, false, "PROJECT_Field_Project_Path_Missing"),
        ]
    );

    let (folder, mut descriptor) = project(ProjectType::ER);
    let program = (Field::DataPath, true, "PROJECT_Configuration_Warning_Missing_Game_Executable");
    assert_eq!(problems(&descriptor, true, std::slice::from_ref(&descriptor)), [program]);
    assert_eq!(effective_name(&descriptor), "project");
    assert_eq!(problems(&descriptor, false, &[])[0], (Field::Name, false, "PROJECT_Field_Name_Missing_Edit"));

    folder.put("game/eldenring.exe", "");
    assert_eq!(problems(&descriptor, true, &[]), []);
    let other = Descriptor {
        project_guid: "1f8fad5b-d9cb-469f-a165-70867728950e".to_owned(),
        project_path: format!("{}/chr/..", display(&folder, "PROJECT")),
        ..descriptor.clone()
    };
    assert_eq!(
        problems(&descriptor, true, &[other]),
        [(Field::ProjectPath, true, "PROJECT_Configuration_Warning_Duplicate_Project_Path")]
    );
    descriptor.project_path = display(&folder, "game/chr");
    assert_eq!(
        problems(&descriptor, true, &[]),
        [(Field::ProjectPath, true, "PROJECT_Configuration_Warning_Project_In_Data_Dir")]
    );

    let mut settings = Settings::default().project;
    assert_eq!(new_project_folder("a", &settings), None);
    settings.Project_Default_Mod_Directory = display(&folder, "");
    assert_eq!(new_project_folder(" a:b ", &settings), Some(folder.path("").join("a_b")));
    assert_eq!(new_project_folder("..", &settings), None);
}

#[test]
fn profiles_for_me3_are_those_of_the_reference() {
    let expected: BTreeMap<String, String> = load("me3.json");
    let folder = TempFolder::new();
    let mut settings = Settings::default().project;
    let mut descriptor = Descriptor { project_guid: ID.to_owned(), ..Descriptor::default() };
    let missing = me3::create_profile(&descriptor, &settings, &keys()).unwrap_err();
    assert_eq!((missing.code, missing.message.as_str()), (ErrorCode::Refused, "PROJECT_Util_ME3_Profile_Missing"));

    settings.Project_ME3_Profile_Directory = display(&folder, "");
    descriptor.project_path = r"D:\Mods\Zoë".to_owned();
    for game in ProjectType::GAMES.into_iter().filter(|game| me3::is_supported(*game)) {
        descriptor.project_type = game;
        descriptor.project_name = format!(" My/{game} mod ");
        me3::create_profile(&descriptor, &settings, &keys()).unwrap();
    }
    let found = folder.tree("").into_iter().map(|(name, data)| (name, String::from_utf8(data).unwrap()));
    assert_eq!(found.collect::<BTreeMap<_, _>>(), expected);

    // Also after the project got another name
    descriptor.project_name = "Other".to_owned();
    let profile = me3::find_profile(&descriptor, &settings).unwrap();
    assert!(profile.file_name().unwrap().to_str().unwrap().starts_with("My_AC6 mod-"));
    descriptor.project_guid = Descriptor::default().project_guid;
    assert_eq!(me3::find_profile(&descriptor, &settings), None);
    assert_eq!(me3::launch(&descriptor, &settings, &keys()).unwrap_err().code, ErrorCode::Refused);

    descriptor.project_guid = ID.to_owned();
    settings.Project_ME3_Executable_Path = "/nowhere/me3".to_owned();
    let error = me3::launch(&descriptor, &settings, &keys()).unwrap_err();
    assert_eq!(error.message, "PROJECT_Util_ME3_Exe_Setting_Missing /nowhere/me3");
}

#[test]
fn copies_of_the_games_files_are_not_deleted() {
    let (folder, mut descriptor) = project(ProjectType::DS1);
    for file in ["chr/a.bnd.prev", "chr/a.bnd.BAK", ".git/refs/heads/x.bak", "chr/a.bnd", "chr/prev"] {
        folder.put(&format!("project/{file}"), "12345");
    }
    folder.put("project/inner/game/b.bnd.bak", "original");
    folder.put("project/inner/game/b.bnd.prev", "1");
    descriptor.data_path = display(&folder, "project/inner/game");
    let names =
        |found: &BackupFiles| -> Vec<String> { found.files.iter().map(|file| file.name.replace('\\', "/")).collect() };

    let found = find_backup_files(&descriptor, &keys()).unwrap();
    assert_eq!(
        names(&found),
        [
            "chr/a.bnd.BAK",
            "chr/a.bnd.prev",
            "inner/game/b.bnd.prev",
            "map/mapstudio/m99_00_00_00.msb.dcx.bak",
            "map/mapstudio/m99_00_00_00.msb.dcx.prev"
        ]
    );
    assert!(found.kept_originals && found.files[0].is_bak && found.files[0].size == 5);

    fs::remove_file(folder.path("project/chr/a.bnd.BAK")).unwrap();
    assert_eq!(delete_backup_files(&found.files, &keys()), []);
    let left = folder.names("project");
    let left: Vec<_> = left.iter().filter(|name| name.contains(".bak") || name.contains("prev")).collect();
    assert_eq!(left, [".git/refs/heads/x.bak", "chr/prev", "inner/game/b.bnd.bak"]);

    descriptor.data_path = display(&folder, "PROJECT/chr/..");
    folder.put("project/chr/c.bnd.bak", "original");
    let found = find_backup_files(&descriptor, &keys()).unwrap();
    assert!(found.kept_originals && names(&found).is_empty());

    descriptor.project_path = display(&folder, "missing");
    assert_eq!(find_backup_files(&descriptor, &keys()).unwrap_err().code, ErrorCode::Io);
}

#[test]
fn folders_of_complete_backups_are_deleted() {
    let (folder, descriptor) = project(ProjectType::DB);
    assert_eq!(find_backup_folders(&descriptor, &keys()).unwrap(), []);
    let model = open(&descriptor, &settings("off"));
    let options = WriteOptions { prev: false, backup: true };
    model.files.write(&VfsPath::new("/regulation.bin").unwrap(), b"new", &options).unwrap();
    folder.put("project/.backup/2020-01-01_00-00-00/a.bin", "123");
    folder.put("project/.backup/note.txt", "mine");
    let found = find_backup_folders(&descriptor, &keys()).unwrap();
    assert_eq!((found.len(), found[0].name.as_str(), found[0].size), (2, "2020-01-01_00-00-00", 3));
    assert_eq!(delete_backup_folders(&found, &keys()), []);
    assert_eq!(folder.names("project/.backup"), ["note.txt"]);
}

#[test]
fn every_text_is_there() {
    let _ = english();
    let read = |file: &str| {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join(file);
        fs::read_to_string(path).unwrap()
    };
    let folder = "src/Smithbox.Data/Assets/Localization/English";
    let texts: String = fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join(folder))
        .unwrap()
        .map(|file| fs::read_to_string(file.unwrap().path()).unwrap())
        .chain([read("tauri/assets/Localization/English/core-project-model.json")])
        .collect();
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/project_model");
    let mut count = 0;
    for file in fs::read_dir(sources).unwrap().map(|file| file.unwrap().path()).filter(|path| path.is_file()) {
        let source = fs::read_to_string(file).unwrap();
        for key in source.split('"').filter(|text| {
            text.starts_with("PROJECT_") && !text.ends_with('_')
                || text.starts_with("SYS_")
                || text.starts_with("EDITOR_D")
        }) {
            assert!(texts.contains(&format!("\"{key}\"")), "{key}");
            count += 1;
        }
    }
    for alias_type in AliasType::ALL {
        assert!(texts.contains(&format!("\"{}\"", alias_type.name_key())), "{alias_type:?}");
    }
    assert!(count > 25);
}
