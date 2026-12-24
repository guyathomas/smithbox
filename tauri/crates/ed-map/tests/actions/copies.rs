//! Copies with numbers of their own, in patterns and in other maps, objects that go to places, and the light atlases.
//! The maps of `copies.json` have the values of each object behind a tab: `P=1 2.5 -3|R=...|E=100|...`

use std::collections::HashMap;

use sb_assets::BtabEntry;
use sb_io::Vector3;
use sb_maps::read::entity_id;

use super::*;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AllCopies {
    settings: Vec<String>,
    games: Vec<GameCopies>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct GameCopies {
    game: String,
    maps: Vec<MapWithValues>,
    ids: Vec<Ids>,
    cases: Vec<CopyCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct MapWithValues {
    objects: String,
    root: String,
    atlases: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Ids {
    map: String,
    used: String,
    given: String,
    made: String,
}

/// What an action did. What is `None` stayed as it was.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct CopyCase {
    kind: String,
    /// In both maps. Those of the second follow the ones of the first.
    objects: String,
    /// The index of its settings.
    settings: usize,
    text: String,
    order: Option<String>,
    tree: Option<String>,
    /// The values of each copy that its original doesn't have, or of each object that it had before.
    #[serde(default)]
    changed: String,
    /// The light atlas entries that are for another part now.
    #[serde(default)]
    renamed: String,
    #[serde(default)]
    with: String,
}

fn copies() -> AllCopies {
    fixture("copies")
}

fn number(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        value => value.as_integer().unwrap().to_string(),
    }
}

fn vector(text: &str) -> Vector3 {
    let [x, y, z] = text.split(' ').map(|number| number.parse().unwrap()).collect::<Vec<_>>()[..] else {
        panic!("{text}")
    };
    Vector3::new(x, y, z)
}

const OWN_NAMES: [&str; 8] =
    ["PartNames", "UnkT54PartName", "PartName1", "PartName2", "PartName3", "PartName4", "PartName5", "PartName6"];
const GROUPS: [&str; 3] = ["EntityGroupIDs", "EntityGroups", "EntityData.EntityGroupIDs"];
const IDS: [&str; 3] = ["EntityID", "Common_EntityID", "EntityData.EntityID"];
const NUMBERS: [&str; 2] = ["InstanceID", "TypeIndex"];

/// The values of an object by their letters.
type Detail = BTreeMap<char, String>;

fn detail_of(text: &str) -> Detail {
    let values = text.split('|').filter_map(|word| Some((word.chars().next()?, word.get(2..)?)));
    // One number can have two shortest texts, and .NET takes the other one
    let read = |(letter, value): (char, &str)| match letter {
        'P' | 'R' | 'S' => (letter, shown(vector(value))),
        _ => (letter, value.to_owned()),
    };
    values.map(read).collect()
}

fn shown(vector: Vector3) -> String {
    format!("{} {} {}", vector.x, vector.y, vector.z)
}

/// Which field has the values of a letter.
fn field_of(map: &OpenMap, object: u32, letter: char) -> Option<&'static str> {
    let fields: &[&str] = match letter {
        'P' => &["Position"],
        'R' => &["Rotation"],
        'S' => &["Scale"],
        'M' => &["ModelName"],
        'E' => &IDS,
        'I' => &NUMBERS,
        'G' => &GROUPS,
        _ => panic!("{letter}"),
    };
    fields.iter().copied().find(|field| map.value(object, field).is_ok())
}

/// The paths of the names in an asset that can be its own.
fn own_names(map: &OpenMap, object: u32) -> Vec<String> {
    let fields = OWN_NAMES.iter().filter_map(|field| Some((*field, map.value(object, field).ok()?)));
    let paths = fields.flat_map(|(field, value)| match value.len() {
        Some(count) => (0..count).map(|index| format!("{field}[{index}]")).collect(),
        None => vec![field.to_owned()],
    });
    paths.collect()
}

/// The values that an object has now, for the letters of another one like it.
fn detail_now(map: &OpenMap, object: u32, like: &Detail) -> Detail {
    let value = |letter: char| {
        if letter == 'N' {
            let names = own_names(map, object);
            return names.iter().map(|path| number(&map.value(object, path).unwrap())).collect::<Vec<_>>().join("/");
        }
        match map.value(object, field_of(map, object, letter).unwrap()).unwrap() {
            Value::Vector3(vector) => shown(vector),
            Value::Array(items) => items.iter().map(number).collect::<Vec<_>>().join(" "),
            value => number(&value),
        }
    };
    like.keys().map(|letter| (*letter, value(*letter))).collect()
}

fn set_detail(world: &mut World, object: u32, detail: &Detail) {
    for (letter, text) in detail {
        if *letter == 'N' {
            let names = own_names(world.session().map_of(object).unwrap(), object);
            for (path, name) in names.iter().zip(text.split('/')).filter(|(_, name)| !name.is_empty()) {
                world.set(object, path, name);
            }
            continue;
        }
        let field = field_of(world.session().map_of(object).unwrap(), object, *letter).unwrap();
        match letter {
            'P' | 'R' | 'S' => {
                let value = Value::Vector3(vector(text));
                world.session().edit_map_of(object).unwrap().set(object, &path(field), value).unwrap();
            }
            'G' => {
                for (index, group) in text.split(' ').enumerate() {
                    world.set(object, &format!("{field}[{index}]"), group);
                }
            }
            _ => world.set(object, field, text),
        }
    }
}

/// As the C# has them, except where the last digits come from the sine of another system.
fn assert_same(found: &Detail, expected: &Detail, context: &str) {
    if cfg!(target_os = "linux") {
        assert_eq!(found, expected, "{context}");
        return;
    }
    assert_eq!(found.len(), expected.len(), "{context}");
    for ((letter, found), expected) in found.iter().zip(expected.values()) {
        if matches!(letter, 'P' | 'R' | 'S') {
            let apart = (vector(found) - vector(expected)).length();
            assert!(apart < 0.01, "{context}: {found} instead of {expected}");
        } else {
            assert_eq!(found, expected, "{context}");
        }
    }
}

pub(super) fn add_atlas(world: &mut World, map: usize, name: &str, entries: &[BtabEntry]) -> u32 {
    let child = |entry: &BtabEntry| NewEntity {
        kind: EntityKind::LightAtlas,
        data: EntityData::object(entry.clone()),
        children: Vec::new(),
    };
    let children = entries.iter().map(child).collect();
    let data = EntityData::File(name.to_owned());
    let node = NewNode { at_root: false, data, kind: EntityKind::Editor, children };
    let path = VfsPath::new(&format!("/map/{name}.btab.dcx")).unwrap();
    let map = world.maps[map];
    let file = NewFile { kind: FileKind::BTAB, path, node: Some(node) };
    MapSession::open_file(&mut world.project, map, file).unwrap();
    world.map_of(map).files().last().unwrap().node.unwrap()
}

pub(super) fn entry(part_name: &str, material_name: &str, atlas_id: i32) -> BtabEntry {
    let (part_name, material_name) = (part_name.to_owned(), material_name.to_owned());
    BtabEntry { part_name, material_name, atlas_id, ..BtabEntry::default() }
}

/// The maps of a game with all their values, and the values of each object.
fn open(shared: Shared, game_name: &str, maps: &[MapWithValues]) -> (World, HashMap<u32, Detail>) {
    let split = |map: &MapWithValues| -> (Vec<String>, Vec<Detail>) {
        let lines = map.objects.lines().map(|line| line.split_once('\t').unwrap_or((line, "")));
        lines.map(|(text, detail)| (text.to_owned(), detail_of(detail))).unzip()
    };
    let (texts, details): (Vec<_>, Vec<_>) = maps.iter().map(split).unzip();
    // The own names among the values are set below, with those that the C# doesn't take for references
    let plain = |line: &String| line.split('|').take(3).collect::<Vec<_>>().join("|");
    let texts: Vec<_> = texts.iter().map(|lines| lines.iter().map(plain).collect::<Vec<_>>().join("\n")).collect();
    let mut world = World::with(shared, game(game_name), &texts.iter().map(String::as_str).collect::<Vec<_>>());
    let mut by_id = HashMap::new();
    for (index, (map, details)) in maps.iter().zip(details).enumerate() {
        for (object, detail) in world.map(index).objects().to_vec().into_iter().zip(details) {
            set_detail(&mut world, object, &detail);
            assert_eq!(detail_now(world.map(index), object, &detail), detail);
            by_id.insert(object, detail);
        }
        let root = world.map(index).root();
        set_detail(&mut world, root, &detail_of(&map.root));
        for atlas in &map.atlases {
            let (name, entries) = atlas.split_once('\n').unwrap();
            let read = |line: &str| {
                let [part, material, id] = line.split('|').collect::<Vec<_>>()[..] else { panic!("{line}") };
                entry(part, material, id.parse().unwrap())
            };
            add_atlas(&mut world, index, name, &entries.lines().map(read).collect::<Vec<_>>());
        }
    }
    (world, by_id)
}

/// The settings of a new installation with those that a text of the generator names.
fn settings_of(text: &str) -> Settings {
    let folder = TempFolder(std::env::temp_dir().join(format!("ed-map-settings-{}", std::process::id())));
    fs::create_dir_all(&folder.0).unwrap();
    let named = text.split_whitespace().map(|setting| setting.split_once('=').unwrap());
    let values: Vec<_> = named.map(|(name, value)| format!("\"{name}\": {}", value.to_lowercase())).collect();
    fs::write(folder.0.join("Configuration.json"), format!("{{ {} }}", values.join(", "))).unwrap();
    let shared = Shared::default();
    sb_settings::load_from(&shared, &folder.0);
    let settings = (*shared.get::<Settings>()).clone();
    assert!(text.is_empty() || settings != Settings::default(), "{text}");
    settings
}

/// Does what the action of a case did. Gives the objects that it made with their originals, or those that it changed.
fn run_case(world: &mut World, case: &CopyCase, objects: &[u32]) -> (String, Vec<(Option<u32>, u32)>) {
    let settings = world.project.shared.get::<Settings>();
    let random = &mut Random::with_seed(1);
    let project = &world.project;
    let own = objects.iter().map(|object| (Some(*object), *object)).collect();
    let other = Some(world.maps[1]);
    let of_copies = |copies: Option<Copies>| {
        let Copies { step, pairs } = copies.unwrap();
        (Some(step), pairs.into_iter().map(|(original, copy)| (Some(original), copy)).collect())
    };
    let (step, changed) = match case.kind.as_str() {
        "Duplicate" => {
            let options = DuplicateOptions::from_settings(&settings, None);
            of_copies(ed_map::actions::duplicate(project, objects, &options, random).unwrap())
        }
        "DuplicateToMap" => {
            let options = DuplicateOptions::from_settings(&settings, other);
            of_copies(ed_map::actions::duplicate(project, objects, &options, random).unwrap())
        }
        "Replicate" => {
            let options = ReplicateOptions::from_settings(&settings);
            of_copies(replicate(project, objects, &options, random).unwrap())
        }
        "MoveToMap" => {
            let keep_world = settings.map_editor.MapEditor_Keep_World_Position_Across_Maps;
            let options = MoveOptions { map: other, keep_world, ..MoveOptions::default() };
            (move_objects(project, objects, &options).unwrap(), own)
        }
        "MoveToPoint" => (move_to_point(project, objects, None, vector(&case.with)).unwrap(), own),
        "Add" => {
            let (texts, details): (Vec<_>, Vec<_>) =
                case.with.lines().map(|line| line.split_once('\t').unwrap()).unzip();
            let map = MapWithValues { objects: case.with.clone(), root: String::new(), atlases: Vec::new() };
            assert_eq!(texts.len(), details.len());
            let (from, _) = open(new_shared(), &format!("{:?}", world.game), &[map]);
            let new = |id: &u32| NewEntity {
                kind: EntityKind::Part,
                data: from.map(0).entity(*id).unwrap().data().clone(),
                children: Vec::new(),
            };
            let new = from.map(0).objects().iter().map(new).collect();
            let ids = IdOptions::for_prefabs(&settings);
            let added = ed_map::actions::add(project, world.maps[0], new, None, &ids).unwrap().unwrap();
            (Some(added.step), added.objects.into_iter().map(|object| (None, object)).collect())
        }
        "Delete" => (delete(project, objects, false).unwrap(), Vec::new()),
        "SetModel" => {
            let model = case.with.as_str().into();
            (set_field(project, objects, &path("ModelName"), &model).unwrap(), own)
        }
        "SetName" | "SetNameAndModel" => {
            let new =
                |(field, text): (&str, &str)| NewValue { object: objects[0], path: path(field), value: text.into() };
            let values = ["Name", "ModelName"].into_iter().zip(case.with.split(' ')).map(new).collect();
            (set_fields(project, values).unwrap(), own)
        }
        "Rename" => {
            let names = objects.iter().copied().zip(case.with.split(' ').map(str::to_owned)).collect();
            (rename(project, names, false).unwrap(), own)
        }
        saved => {
            let Vector3 { x, y, z } = vector(&case.with);
            let value = sb_settings::Vector3 { x, y, z };
            let saved = project.shared.update::<Settings, _>(|Settings { map_editor, .. }| match saved {
                "SavedPosition" => {
                    map_editor.SavedPosition = value;
                    Saved::Position
                }
                "SavedRotation" => {
                    map_editor.SavedRotation = value;
                    Saved::Rotation
                }
                "SavedScale" => {
                    map_editor.SavedScale = value;
                    Saved::Scale
                }
                other => panic!("{other}"),
            });
            (apply_saved(project, objects, saved).unwrap(), own)
        }
    };
    let step = step.unwrap();
    let text = step.describe().name;
    world.run(step);
    (text, changed)
}

#[test]
fn copies_and_places_are_those_of_the_csharp() {
    let AllCopies { settings: texts, games } = copies();
    let settings: Vec<_> = texts.iter().map(|text| settings_of(text)).collect();
    let mut count = 0;
    for GameCopies { game, maps, cases, .. } in games {
        let shared = new_shared();
        for case in cases {
            let context = format!("{game}: {} {} {}", case.kind, case.objects, texts[case.settings]);
            shared.update::<Settings, _>(|used| *used = settings[case.settings].clone());
            let (mut world, details) = open(shared.clone(), &game, &maps);
            let old: Vec<_> = (0..2).flat_map(|map| world.map(map).objects().to_vec()).collect();
            let atlas_nodes: Vec<_> = (0..2).map(|map| atlas_files(world.map(map)).collect::<Vec<_>>()).collect();
            let shown = |world: &World, map: usize, objects: &[u32]| {
                let map = world.map(map);
                let name = |id: u32| match map.entity(id).unwrap().kind() {
                    EntityKind::LightAtlas => {
                        let [part, material] = ["PartName", "MaterialName"].map(|field| map.value(id, field).unwrap());
                        format!("{}:{}", number(&part), number(&material))
                    }
                    _ => map.name_of(id).into_owned(),
                };
                numbered(objects.iter().map(|id| {
                    let number = old.iter().position(|old| old == id);
                    (number, if number.is_none() { name(*id) } else { String::new() })
                }))
            };
            let places = |world: &World| {
                let orders: Vec<_> = (0..2).map(|map| shown(world, map, world.map(map).objects())).collect();
                let mut trees = Vec::new();
                for (index, nodes) in atlas_nodes.iter().enumerate() {
                    let map = world.map(index);
                    trees.extend(nodes.iter().map(|node| shown(world, index, map.entity(*node).unwrap().children())));
                    trees.push(shown(world, index, &map.entity(map.root()).unwrap().children()[1..]));
                }
                (orders.join("\n"), trees.join("\n"))
            };
            let part_names = |world: &World| -> Vec<String> {
                let name = |id: &u32| {
                    let value =
                        world.project.parts.get::<MapSession>().unwrap().map_of(*id).ok()?.value(*id, "PartName");
                    value.ok().map(|value| number(&value))
                };
                old.iter().map(|id| name(id).unwrap_or_default()).collect()
            };
            let (start, start_names) = (places(&world), part_names(&world));

            let objects: Vec<_> = numbers(&case.objects).iter().map(|index| old[*index]).collect();
            let (text, changed) = run_case(&mut world, &case, &objects);
            assert_eq!(text, case.text, "{context}");
            let (order, tree) = places(&world);
            assert_eq!(order, case.order.clone().unwrap_or(start.0), "{context}");
            let expected = match case.tree.as_deref() {
                Some("as Order") => order,
                tree => tree.unwrap_or(&start.1).to_owned(),
            };
            assert_eq!(tree, expected, "{context}");

            let mut lines = case.changed.split('\n');
            for (original, object) in changed {
                let mut expected = original.map(|original| details[&original].clone()).unwrap_or_default();
                expected.extend(detail_of(lines.next().unwrap()));
                if game == "DS2S" && case.kind == "Replicate" {
                    // They are all left as the original is
                    expected.retain(|letter, _| !matches!(letter, 'P' | 'R' | 'S'));
                }
                let found = detail_now(world.session().map_of(object).unwrap(), object, &expected);
                assert_same(&found, &expected, &context);
            }
            assert_eq!(lines.next().unwrap_or_default(), "", "{context}");

            let renamed = part_names(&world).into_iter().zip(start_names).enumerate();
            let renamed = renamed.filter(|(_, (new, old))| new != old && !new.is_empty());
            let renamed: Vec<_> = renamed.map(|(index, (new, _))| format!("{index}:{new}")).collect();
            assert_eq!(renamed.join(" "), case.renamed, "{context}");
            count += 1;
        }
    }
    assert!(count > 200, "{count} actions");
}

#[test]
fn entity_ids_are_those_of_the_csharp() {
    let mut count = 0;
    for GameCopies { game: name, ids, .. } in copies().games {
        for Ids { map, used, given, made } in ids {
            let class = "Part|MapPiece|part";
            let lines = vec![class; numbers(&used).len()].join("\n");
            let mut world = World::named(new_shared(), game(&name), [(map.clone(), lines.as_str())]);
            for (object, id) in world.map(0).objects().to_vec().into_iter().zip(used.split(' ')) {
                match field_of(world.map(0), object, 'E') {
                    Some(field) => world.set(object, field, id),
                    // The objects of Dark Souls II have none
                    None => assert!(made.split(' ').all(|id| id == "0")),
                }
            }
            let has_ids = world.map(0).entries().any(|(.., entry)| entity_id(entry).is_some());
            let mut used = UsedIds::of(world.map(0));
            let ids = |text: &str| text.split(' ').map(|id| id.parse::<i64>().unwrap()).collect::<Vec<_>>();
            for (given, made) in ids(&given).into_iter().zip(ids(&made)).filter(|_| has_ids) {
                assert_eq!(used.entity_id(given), made, "{name}: {given} in {map}");
                count += 1;
            }
        }
    }
    assert!(count > 500, "{count} numbers");
}
