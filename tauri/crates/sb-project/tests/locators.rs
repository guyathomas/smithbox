//! Compares with what the C# gives: parity-app/Generators/RendererLocators.cs.
//!
//! C# has two ways to say that there is no file: the path "/" and an exception. Both are `None` here.

#[allow(dead_code)]
mod common;

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;

use common::TempFolder;
use indexmap::IndexMap;
use sb_contract::{Descriptor, ProjectType};
use sb_project::locators::*;
use sb_project::project_model::{new_descriptor, GameProfile, ProjectModel};
use sb_project::vfs::{english, VfsPath};
use sb_settings::settings::HavokCollisionType;
use sb_settings::{Assets, Settings};
use serde::de::IgnoredAny;
use serde::Deserialize;

fn fixture(name: &str) -> String {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/locators");
    fs::read_to_string(folder.join(name)).unwrap()
}

fn load<T: for<'de> Deserialize<'de>>(name: &str) -> T {
    serde_json::from_str(&fixture(name)).unwrap()
}

fn game(name: &str) -> ProjectType {
    ProjectType::GAMES.into_iter().find(|game| game.folder() == name).unwrap()
}

/// A project with empty files.
fn open(game: ProjectType, project_files: &[String], game_files: &[String]) -> (TempFolder, ProjectModel) {
    let folder = TempFolder::new();
    for (root, files) in [("project", project_files), ("game", game_files)] {
        fs::create_dir_all(folder.path(root)).unwrap();
        files.iter().for_each(|file| folder.put(&format!("{root}/{}", file.trim_start_matches('/')), ""));
    }
    let descriptor = Descriptor {
        project_path: folder.path("project").display().to_string(),
        data_path: folder.path("game").display().to_string(),
        project_type: game,
        ..new_descriptor()
    };
    let (model, _) = ProjectModel::open(&descriptor, &Settings::default(), &english(), |_| Ok(())).unwrap();
    (folder, model)
}

/// The same files, but not the file list, in every game.
fn for_every_game(files: &[String]) -> (TempFolder, BTreeMap<&'static str, ProjectModel>) {
    let (folder, project) = open(ProjectType::DB, files, &[]);
    let of = |game: ProjectType| (game.folder(), ProjectModel { profile: GameProfile::of(game), ..project.clone() });
    (folder, ProjectType::GAMES.into_iter().map(of).collect())
}

/// For each call its results, with the games that give each.
type Results = BTreeMap<String, BTreeMap<String, String>>;

/// Calls `compare` with a project, a call and its result, for every call in every game.
fn for_every_result(name: &str, compare: impl Fn(&ProjectModel, &str, &str)) {
    let (_folder, projects) = for_every_game(&[]);
    for (call, results) in load::<Results>(name) {
        let results: Vec<_> =
            results.iter().flat_map(|(result, games)| games.split(' ').map(move |game| (game, result))).collect();
        assert_eq!(results.len(), ProjectType::GAMES.len(), "{call}");
        results.iter().for_each(|(game, result)| compare(&projects[game], &call, result));
    }
}

fn show(path: Option<VfsPath>) -> String {
    path.map_or_else(|| "/".to_owned(), |path| path.to_string())
}

/// A path as C# has it, if it can be a file.
fn file(result: &str) -> String {
    show(VfsPath::new(result).ok())
}

/// C# looks for the leg parts of Dark Souls II outside of their folder.
fn file_of_part(project: &ProjectModel, id: &str, result: &str) -> String {
    if project.profile.ds2_layout && id.starts_with("lg") {
        file(&result.replace("/parts/", "/parts/leg/"))
    } else {
        file(result)
    }
}

/// Its fields, its name and its file.
fn describe(project: &ProjectModel, asset: &ResourceDescriptor) -> String {
    let text = |text: &Option<String>| text.as_deref().unwrap_or("-").to_owned();
    let file = show(asset.container(project));
    [text(&asset.asset_name), text(&asset.archive), text(&asset.virtual_path), asset.name(), file].join("|")
}

/// `result` has the same of each asset, "none", or an exception, from the asset or from its file.
fn assert_assets(project: &ProjectModel, call: &str, found: &[ResourceDescriptor], result: &str) {
    let found: Vec<_> = found.iter().map(|asset| describe(project, asset)).collect();
    let expected: Vec<_> = result
        .split("; ")
        .filter_map(|asset| asset.rsplit_once('|'))
        .map(|(asset, path)| format!("{asset}|{}", file(path)))
        .collect();
    let has_no_file = result.starts_with('<') && found.iter().all(|asset| asset.ends_with("|/"));
    assert!(has_no_file || found == expected, "{:?} {call}: {found:?}, not {result}", project.profile.project_type);
}

/// `None` for an exception.
fn text(result: &str) -> Option<&str> {
    (!result.starts_with('<')).then_some(result)
}

#[test]
fn every_line_of_the_golden_file_of_the_reference() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src/Smithbox.Tests/Golden/PathBuilder.golden.txt");
    let text = fs::read_to_string(path).unwrap();
    // All files exist in the C# test, so both ways in which a game may have one do here
    let results =
        text.lines().filter_map(|line| Some(line.split_once(" => ")?.1)).filter(|result| result.contains('.'));
    let files: HashSet<_> = results.flat_map(|file| [file.to_owned(), format!("{file}.dcx")]).collect();
    let (_folder, projects) = for_every_game(&files.into_iter().collect::<Vec<_>>());

    let mut project = None;
    let (mut lines, mut nothing) = (0, 0);
    for line in text.lines() {
        if let Some(game) = line.strip_prefix("## ") {
            project = projects.get(game);
            continue;
        }
        let (call, result) = line.split_once(" => ").unwrap();
        let project = project.unwrap();
        match call.strip_prefix("asset map ") {
            Some(map) => assert_eq!(asset_map_id(project, map).as_deref(), Some(result), "{line}"),
            // "loose" paths have no slash in front in C#
            None => assert_eq!(show(relative_path(project, call)), file(result), "{line}"),
        }
        lines += 1;
        nothing += usize::from(result == "/");
    }
    assert_eq!((lines, nothing), (559, 51));
}

/// The cases of PathBuilderTests.cs.
#[test]
fn the_paths_of_the_reference_tests() {
    use ProjectType::*;

    let (_folder, projects) = for_every_game(&[]);
    let model = "map/m10_00_00_00/model/m0000b0";
    let low = "map/m10_00_00_00/hit/lo/h0000b0.hkx";
    let high = "map/m10_00_00_00/hit/hi/h0000b0.hkx";
    let navmesh = "map/m10_00_00_00/nav";
    let (character, textures) = ("chr/c1000/model", "chr/c1000/tex");
    let cases = [
        (DS1, model, "/map/m10_00_00_00/m0000b0.flver"),
        (DS1R, model, "/map/m10_00_00_00/m0000b0.flver.dcx"),
        (BB, model, "/map/m10_00_00_00/m0000b0.flver.dcx"),
        (DS3, model, "/map/m10_00_00_00/m0000b0.mapbnd.dcx"),
        (SDT, model, "/map/m10_00_00_00/m0000b0.mapbnd.dcx"),
        (ER, model, "/map/m10/m10_00_00_00/m0000b0.mapbnd.dcx"),
        (AC6, model, "/map/m10/m10_00_00_00/m0000b0.mapbnd.dcx"),
        (DS2S, model, "/model/map/m10_00_00_00.mapbhd"),
        (DS1R, low, "/map/m10_00_00_00/l10_00_00_00.hkxbhd"),
        (DS1R, high, "/map/m10_00_00_00/h10_00_00_00.hkxbhd"),
        (DS3, low, "/map/m10_00_00_00/l10_00_00_00.hkxbhd"),
        (DS2S, low, "/model/map/l10_00_00_00.hkxbhd"),
        (DS2S, high, "/model/map/h10_00_00_00.hkxbhd"),
        (DS2, low, "/model/map/h10_00_00_00.hkxbhd"),
        (DS1, navmesh, "/map/m10_00_00_00/m10_00_00_00.nvmbnd"),
        (DS1R, navmesh, "/map/m10_00_00_00/m10_00_00_00.nvmbnd.dcx"),
        (DS1, character, "/chr/c1000.chrbnd"),
        (DS2S, character, "/model/chr/c1000.bnd"),
        (DS3, character, "/chr/c1000.chrbnd.dcx"),
        (ER, character, "/chr/c1000.chrbnd.dcx"),
        (DS2S, textures, "/model/chr/c1000.texbnd"),
        (DS1R, textures, "/chr/c1000.chrbnd.dcx"),
        (DS3, textures, "/chr/c1000.texbnd.dcx"),
        (SDT, textures, "/chr/c1000.texbnd.dcx"),
        (ER, "loose/flver/c1000.flver", "/c1000.flver"),
    ];
    for (game, path, expected) in cases {
        assert_eq!(show(relative_path(&projects[game.folder()], path)), expected, "{game:?} {path}");
    }
    let maps = [
        (ER, "m10_01_00_00", "m10_01_00_00"),
        (DS3, "m30_01_00_00", "m30_01_00_00"),
        (DS1R, "m10_01_00_00", "m10_01_00_00"),
        (DS1R, "m99_00_00_01", "m99_00_00_01"),
        (BB, "m29_12_34_56", "m29_00_00_00"),
    ];
    for (game, map, expected) in maps {
        assert_eq!(asset_map_id(&projects[game.folder()], map).as_deref(), Some(expected), "{game:?} {map}");
    }
}

#[test]
fn every_virtual_path_leads_to_the_file_of_the_reference() {
    for_every_result("paths.json", |project, path, result| {
        let expected = file_of_part(project, path.strip_prefix("parts/").unwrap_or_default(), result);
        assert_eq!(show(relative_path(project, path)), expected, "{:?} {path:?}", project.profile.project_type);
    });
    for_every_result("asset_maps.json", |project, map, result| {
        let expected = text(result);
        assert_eq!(asset_map_id(project, map).as_deref(), expected, "{:?} {map:?}", project.profile.project_type);
    });
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RandomPaths {
    kinds: Vec<String>,
    names: Vec<String>,
    words: Vec<String>,
    details: Vec<String>,
    digests: BTreeMap<String, BTreeMap<String, String>>,
}

#[test]
fn many_random_paths_lead_to_the_files_of_the_reference() {
    let RandomPaths { kinds, names, words, details, digests } = load("random_paths.json");
    let (_folder, projects) = for_every_game(&[]);
    let mut state = 1_u64;
    let mut pick = |parts: &[String]| {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        parts[(state >> 33) as usize % parts.len()].clone()
    };
    for kind in kinds {
        let parts = [&names, &words, &details, &details];
        let mut path =
            |i: usize| parts[..i % 5].iter().fold(kind.clone(), |path, parts| format!("{path}/{}", pick(parts)));
        let paths: Vec<_> = (0..3000).map(&mut path).collect();
        for (game, project) in &projects {
            let files = paths.iter().map(|path| show(relative_path(project, path)));
            assert_eq!(digest(files), digests[&kind][*game], "{game} {kind}");
        }
    }
}

/// The files are those that the C# gives with .NET's `Path` for Windows in place of the one for Linux.
#[test]
fn slashes_of_both_kinds_separate_as_on_windows() {
    use ProjectType::*;

    let (_folder, projects) = for_every_game(&[]);
    let cases = [
        // A part that starts with a slash drops those before it
        (ER, r"chr/\c1000/model", "/c1000.chrbnd.dcx"),
        (ER, r"map/m10_00_00_00/model/\\m0", "/m0.mapbnd.dcx"),
        (DS1, r"map/m10_00_00_00/hit/lo/\x.hkx", "/x.hkx"),
        (DES, r"map/tex/\m02/own", "/m02.tpf"),
        (DS2S, r"parts/wp\x/model", "/model/parts/weapon/wp/x.bnd"),
        (DS2S, r"menu/ic_area_\x/tex", "/menu/tex/icon/bonfire_area/ic_area_/x.tpf"),
        (DS3, r"map/tex/m10\/0000", "/map/m10/m10/_0000.tpfbhd"),
        (ER, r"chr/a\/model", "/chr/a/.chrbnd.dcx"),
        // Only the file name of a collision counts
        (ER, r"obj/aeg099_001/collision/x\y.z\a.b.hkx", "/asset/aeg/aeg099/a.b.geomhkxbnd.dcx"),
        (AC6, r"obj/aeg099_001/collision/a.b\c", "/asset/environment/geometry/c.geomhkxbnd.dcx"),
        // These have a file in C#, one that can't be
        (ER, r"chr/..\c1000/model", "/"),
        (ER, "chr/c:/model", "/"),
    ];
    for (game, path, expected) in cases {
        assert_eq!(show(relative_path(&projects[game.folder()], path)), expected, "{game:?} {path}");
    }
}

#[test]
fn no_text_makes_it_fail() {
    const ODD: [&str; 14] =
        ["", "m", "m1", "é", "日", "m𝒳", "𝒳𝒴", r"\", r"a\", r"\\a", "c:", "..", "m10\0", "m100_x*?<é日本語"];
    let (_folder, projects) = for_every_game(&[]);
    for project in projects.values() {
        let references = textures::DesReferences::new(project.clone());
        for (a, b) in ODD.iter().flat_map(|a| ODD.iter().map(move |b| (*a, *b))) {
            for kind in ["loose/flver", "map", "map/tex", "chr", "obj", "parts", "menu", "aet", "aat", "systex", "sfx"]
            {
                for word in ["model", "tex", "hit", "connect", "nav", "navvol", "envmap", "collision", ""] {
                    relative_path(project, &format!("{kind}/{a}/{word}/{b}"));
                    references.containers(&format!("{a}/{kind}/{b}/{word}"));
                }
            }
            asset_map_id(project, a);
            models::map_asset_name(project, a, b);
            models::map_model_name(project, a, b);
            let layers = [-1, 0, 1, 2].map(HavokCollisionType);
            let mut found = vec![models::map_piece(project, a, b), models::navmeshes(a), models::navmesh(a, b)];
            found.extend(layers.iter().filter_map(|layer| models::map_collision(project, a, b, *layer)));
            found.extend(layers.iter().filter_map(|layer| models::placed_object_collision(project, a, *layer)));
            found.extend(models::connect_collision(project, a, b).into_iter().chain(models::nvm(project, a, b)));
            found.extend([models::nav_volumes(a), models::character(project, a), models::object(project, a)]);
            found.extend(models::nav_volume(a).into_iter().chain(textures::dol_lightmaps(a)));
            found.extend([models::part(project, a), models::object_collision(project, a, b, Some(b))]);
            found.extend(textures::map_textures(project, a));
            found.extend([textures::character_textures(project, a), textures::object_textures(a)]);
            found.extend([textures::part_textures(a), textures::asset_textures(a), textures::common_textures(a)]);
            found.push(textures::env_map_textures(a, b));
            found.iter().for_each(|asset| _ = (asset.name(), asset.container(project)));
            resource_name::nested_split_data_path(a, &format!("{b}bhd"));
            upgraded_texture(project, a);
        }
    }
}

#[test]
fn models_are_where_the_reference_has_them() {
    for_every_result("models.json", |project, call, result| {
        let arguments: Vec<_> = call.split('|').collect();
        let layer = |text: &str| HavokCollisionType(text.parse().unwrap());
        let name = |name: Option<String>| assert_eq!(name.as_deref(), text(result));
        let found = match arguments[..] {
            ["asset_name", map, model] => return name(models::map_asset_name(project, map, model)),
            ["model_name", map, model] => return name(models::map_model_name(project, map, model)),
            ["map_piece", map, name] => Some(models::map_piece(project, map, name)),
            ["map_collision", map, name, of] => models::map_collision(project, map, name, layer(of)),
            ["connect_collision", map, name] => models::connect_collision(project, map, name),
            ["nvm", map, name] => models::nvm(project, map, name),
            ["navmesh", map, name] => Some(models::navmesh(map, name)),
            ["navmeshes", map] => Some(models::navmeshes(map)),
            ["nav_volumes", map] => Some(models::nav_volumes(map)),
            ["nav_volume", map] => models::nav_volume(map),
            ["character", id] => Some(models::character(project, id)),
            ["object", id] => Some(models::object(project, id)),
            ["part", id] => Some(models::part(project, id)),
            ["object_collision", id, name] => Some(models::object_collision(project, id, name, None)),
            ["object_collision", id, name, binder] => Some(models::object_collision(project, id, name, Some(binder))),
            ["placed_object_collision", id, of] => models::placed_object_collision(project, id, layer(of)),
            _ => panic!("{call}"),
        };
        assert_assets(project, call, &found.into_iter().collect::<Vec<_>>(), result);
    });
}

#[test]
fn textures_are_where_the_reference_has_them() {
    for_every_result("textures.json", |project, call, result| {
        let (kind, id) = call.split_once('|').unwrap_or((call, ""));
        let found = match kind {
            // These need a file list
            "map_textures" if result == "files" => return,
            "map_textures" => textures::map_textures(project, id),
            "dol_lightmaps" => textures::dol_lightmaps(id).into_iter().collect(),
            "env_map_textures" => vec![textures::env_map_textures(id, &format!("{id}_envmap_00_High_00"))],
            "character_textures" => vec![textures::character_textures(project, id)],
            "character_textures_binder" => {
                let found = textures::character_textures(project, id).container(project);
                return assert_eq!(show(found), file(result), "{:?} {call}", project.profile.project_type);
            }
            "object_textures" => vec![textures::object_textures(id)],
            "part_textures" => vec![textures::part_textures(id)],
            "asset_textures" => vec![textures::asset_textures(id)],
            "common_textures" => vec![textures::common_textures(id)],
            "des_common_textures" => textures::des_common_textures().into(),
            "system_textures" => vec![textures::system_textures()],
            _ => panic!("{call}"),
        };
        assert_assets(project, call, &found, result);
    });
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Names {
    names: Vec<Name>,
    nested: Vec<Nested>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Name {
    name: String,
    normalized: String,
    file: String,
    is_tpf: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Nested {
    binder: String,
    header: String,
    data: String,
}

#[test]
fn resources_have_the_names_of_the_reference() {
    let Names { names, nested } = load("names.json");
    for Name { name, normalized, file, is_tpf } in names {
        assert_eq!(resource_name::normalize(&name), normalized, "{name:?}");
        assert_eq!(resource_name::file_name(&name), file, "{name:?}");
        assert_eq!(resource_name::is_tpf(&name), is_tpf, "{name:?}");
    }
    for Nested { binder, header, data } in nested {
        assert_eq!(resource_name::nested_split_data_path(&binder, &header), data, "{header:?} in {binder:?}");
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WithFiles {
    project: Vec<String>,
    game: Vec<String>,
    results: IndexMap<String, Vec<String>>,
}

#[test]
fn files_in_the_project_and_the_game_are_found_as_in_the_reference() {
    for (name, WithFiles { project, game: game_files, results }) in load::<BTreeMap<String, WithFiles>>("files.json") {
        let (_folder, project) = open(game(&name), &project, &game_files);
        let references = textures::DesReferences::new(project.clone());
        for (call, expected) in results {
            let (kind, rest) = call.split_once('|').unwrap();
            let one = expected.first().map_or("", String::as_str);
            let (found, expected) = match kind {
                "file" => (vec![show(relative_path(&project, rest))], vec![file(one)]),
                "map_textures" => {
                    let textures = textures::map_textures(&project, rest);
                    // C# fails for all of an area when one of its files has a short name
                    if rest == "m05_00_00_00" {
                        assert_eq!(expected, ["<ArgumentOutOfRangeException>"]);
                        assert_eq!(textures[0].virtual_path.as_deref(), Some("map/tex/m05/0000"));
                        continue;
                    }
                    let show = |found: &ResourceDescriptor| {
                        format!("{} {}", found.virtual_path.as_deref().unwrap(), show(found.container(&project)))
                    };
                    let expected = expected.into_iter().filter(|result| !result.starts_with('<')).collect();
                    (textures.iter().map(show).collect(), expected)
                }
                "references" => (references.containers(rest).iter().map(VfsPath::to_string).collect(), expected),
                "placed_object_collision" => {
                    let (id, layer) = rest.split_once('|').unwrap();
                    let layer = HavokCollisionType(layer.parse().unwrap());
                    let found: Vec<_> = models::placed_object_collision(&project, id, layer).into_iter().collect();
                    assert_assets(&project, &call, &found, one);
                    continue;
                }
                "upgraded" => (vec![upgraded_texture(&project, rest).to_owned()], expected),
                _ => panic!("{call}"),
            };
            assert_eq!(found, expected, "{name} {call}");
        }
    }
}

#[test]
fn files_are_found_in_any_case() {
    let files = ["MAP/M02_00_00_00/M0000B0.FLVER.DCX", "CHR/C1000/C1000.TPF"].map(str::to_owned);
    let (_folder, projects) = for_every_game(&files);
    let of = |game: &str, path| show(relative_path(&projects[game], path));
    assert_eq!(of("DES", "map/m02_00_00_00/model/m0000b0"), "/map/m02_00_00_00/m0000b0.flver.dcx");
    assert_eq!(of("DES", "map/m02_00_00_00/model/m0001b0"), "/map/m02_00_00_00/m0001b0.flver");
    assert_eq!(of("DS1", "chr/c1000/tex"), "/chr/c1000/c1000.tpf");
    assert_eq!(of("DS1", "chr/c1001/tex"), "/chr/c1001.chrbnd");
}

#[test]
fn a_map_of_demons_souls_has_textures_of_its_own() {
    let files = ["map/m02_00_00_00/m02_00_00_00.tpf", "map/m02/m02.tpf"].map(str::to_owned);
    let (_folder, projects) = for_every_game(&files);
    let of = |map| {
        let textures = textures::map_textures(&projects["DES"], map);
        textures.into_iter().map(|textures| textures.virtual_path.unwrap()).collect::<Vec<_>>()
    };
    assert_eq!(of("m02_00_00_00"), ["map/tex/m02_00_00_00/own"]);
    assert!(of("m02_01_00_00").is_empty());
    // An area isn't a map
    assert!(of("m02").is_empty());
    // Only when its virtual path leads to the file
    assert!(of(r"\m02_00_00_00").is_empty());
}

#[test]
fn the_files_of_a_source_are_looked_for_once() {
    let (folder, project) = open(ProjectType::DES, &["chr/c1000/c1000.tpf".to_owned()], &[]);
    let references = textures::DesReferences::new(project);
    let found = references.containers(r"N:\data\Model\chr\c1000\tex\a.tga");
    assert_eq!(found.len(), 1);
    fs::remove_file(folder.path("project/chr/c1000/c1000.tpf")).unwrap();
    assert!(Arc::ptr_eq(&found, &references.containers("CHR/C1000/TEX/b.tga")));
}

/// In the order of the file, which the generator uses too.
fn names_in(path: &str, table: &str) -> Vec<String> {
    let text = fs::read_to_string(Assets::path(path)).unwrap();
    let mut file: IndexMap<String, serde_json::Value> = serde_json::from_str(&text).unwrap();
    let names: IndexMap<String, IgnoredAny> = serde_json::from_value(file.swap_remove(table).unwrap()).unwrap();
    names.into_keys().collect()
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

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct IndexResults {
    textures: String,
    upper: String,
    odd: Vec<String>,
}

#[test]
fn every_texture_of_the_shipped_indexes_is_where_the_reference_finds_it() {
    let expected: BTreeMap<String, Option<IndexResults>> = load("indexes.json");
    assert_eq!(expected.len(), 14);
    assert!(TextureIndex::of(ProjectType::Undefined).is_none());
    for game in ProjectType::GAMES {
        let index = TextureIndex::of(game);
        assert_eq!(index.is_some(), expected[game.folder()].is_some());
        let (Some(index), Some(expected)) = (index, &expected[game.folder()]) else { continue };
        let line = |name: &str| {
            let holders: Vec<_> = index.find(name).map(|holder| format!("{},{}", holder.path, holder.rank)).collect();
            format!("{name}: {}", holders.join(" "))
        };
        let names = names_in(&format!("Texture Indexes/{}.json", game.folder()), "Textures");
        assert_eq!(digest(names.iter().map(|name| line(name))), expected.textures, "{game:?}");
        assert_eq!(digest(names.iter().map(|name| line(&name.to_ascii_uppercase()))), expected.upper, "{game:?}");
        for odd in &expected.odd {
            assert_eq!(&line(odd.split(": ").next().unwrap()), odd, "{game:?}");
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Choices {
    project: Vec<String>,
    game: Vec<String>,
    choices: Vec<Choice>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Choice {
    name: String,
    loaded: HashSet<VfsPath>,
    queued: HashSet<VfsPath>,
    tried: HashSet<VfsPath>,
    chosen: Option<VfsPath>,
}

#[test]
fn a_missing_texture_is_loaded_from_the_file_the_reference_chooses() {
    let mut chosen = 0;
    for (name, Choices { project, game: game_files, choices }) in load::<BTreeMap<String, Choices>>("choices.json") {
        let (_folder, project) = open(game(&name), &project, &game_files);
        for Choice { name, loaded, queued, tried, chosen: expected } in choices {
            let is_present = |path: &VfsPath| loaded.contains(path) || queued.contains(path);
            let found = choose_container(&project, &name, is_present, |path| tried.contains(path));
            assert_eq!(found, expected.as_ref(), "{name}");
            chosen += usize::from(found.is_some());
        }
    }
    assert_eq!(chosen, 82);
}

#[test]
fn textures_are_upgraded_as_in_the_reference() {
    let (_folder, projects) = for_every_game(&[]);
    for (name, expected) in load::<BTreeMap<String, String>>("upgrades.json") {
        assert_eq!(upgraded_texture(&projects["BB"], &name), expected);
        assert_eq!(upgraded_texture(&projects["ER"], &name), name);
    }
}
