//! What follows objects by their names: light atlas entries, selection groups and community names. Undo takes the last
//! change back first and by what was changed, not by its name, which the C# doesn't.

use sb_io::Vector2;

use super::copies::{add_atlas, entry};
use super::*;

const PIECES: &str = "\
Part|MapPiece|m1_0000|ModelName=m1
Part|MapPiece|m1_0001|ModelName=m1
Part|MapPiece|m2_0000|ModelName=m2
Part|MapPiece|m2_0001|ModelName=m2
Region|Event|spot";
/// `m1_0002` is of no part, and stands between the entries of parts.
const FIRST: &str = "m1_0000:a m1_0002:x m1_0001:a m1_0001:b m2_0000:c m2_0001:d";
const SECOND: &str = "m2_0000:e m1_0000:f";

/// Two maps with light atlases, and with groups and names for the parts of the first.
struct Atlases {
    world: World,
    files: Vec<u32>,
}

impl Atlases {
    fn new() -> Self {
        let mut world = World::new(ProjectType::DS3, &[PIECES, "Part|MapPiece|m1_0007|ModelName=m1\nRegion|Event|end"]);
        let files =
            [(0, "m10_00_00_00_0000", FIRST), (0, "m10_00_00_00_0001", SECOND), (1, "m11_00_00_00_0000", "m1_0007:z")];
        let files = files.map(|(map, name, entries)| {
            let entries: Vec<_> = (1..).zip(entries.split(' ')).map(|(id, text)| numbered_entry(id, text)).collect();
            add_atlas(&mut world, map, name, &entries)
        });
        let map = world.map(0).name().to_owned();
        let mut data = MapData::default();
        data.object_names.set(&map, "m1_0000", "Arch");
        data.object_names.set(&map, "m1_0001", "Stairs");
        data.object_names.set(&map, "m1_0002", "Gone");
        for (guid, objects) in [("1", vec!["m2_0000", "m1_0000", "spot"]), ("2", vec!["m1_0001", "m2_0001"])] {
            let objects = objects.into_iter().map(str::to_owned).collect();
            data.groups.add(&map, MapGroupEntry { guid: guid.into(), objects, ..MapGroupEntry::default() });
        }
        world.project.parts.insert(data);
        Self { world, files: files.to_vec() }
    }

    fn ids<const N: usize>(&self, names: [&str; N]) -> [u32; N] {
        self.world.ids(names)
    }

    /// The entries of a file, each with its number behind the name of the material: `m1_0000:a1`.
    fn file(&self, index: usize) -> String {
        let map = self.world.project.parts.get::<MapSession>().unwrap().map_of(self.files[index]).unwrap();
        let text = |id: &u32| {
            let [part, material] = ["PartName", "MaterialName"].map(|field| map.value(*id, field).unwrap());
            let id = map.value(*id, "AtlasID").unwrap().as_integer().unwrap();
            format!("{}:{}{id}", part.as_str().unwrap(), material.as_str().unwrap())
        };
        map.entity(self.files[index]).unwrap().children().iter().map(text).collect::<Vec<_>>().join(" ")
    }

    fn lists(&self) -> (Vec<Vec<String>>, Vec<String>) {
        lists(&self.world.project)
    }

    /// Does, undoes and redoes a step twice, and compares all of the project.
    fn run(&mut self, step: Result<Option<MapStep>>) -> Changes {
        let step = step.unwrap().unwrap();
        let all = |project: &Project| (state(project), lists(project));
        assert_undo(&mut self.world.project, step.history(), Box::new(step), all).applied
    }
}

fn numbered_entry(id: i32, text: &str) -> sb_assets::BtabEntry {
    let (part, material) = text.split_once(':').unwrap();
    let number = id as f32;
    let (uv_offset, uv_scale) = (Vector2::new(number, 0.5), Vector2::new(0.25, number));
    sb_assets::BtabEntry { uv_offset, uv_scale, ..entry(part, material, id) }
}

/// The objects in the groups of the first map in their order, and the community names by object.
fn lists(project: &Project) -> (Vec<Vec<String>>, Vec<String>) {
    let data = project.parts.get::<MapData>().unwrap();
    let map = "m10_00_00_00";
    let groups = data.groups.of(map).iter().map(|group| group.objects.clone()).collect();
    let objects = ["m1_0000", "m1_0001", "m1_0002", "m2_0000", "m2_0001", "m2_0002", "arch"];
    let named = |object: &str| Some(format!("{object}={}", data.object_names.get(map, object)?));
    (groups, objects.into_iter().filter_map(named).collect())
}

fn words<const N: usize>(words: [&str; N]) -> Vec<String> {
    words.map(str::to_owned).to_vec()
}

#[test]
fn entries_change_with_the_models_of_their_parts() {
    let mut atlases = Atlases::new();
    let [first, second, model] = atlases.ids(["m1_0000", "m1_0001", "m2_0001"]);
    let project = &atlases.world.project;
    let changes = atlases.run(set_field(project, &[first, second], &path("ModelName"), &"m2".into()));
    // Both get the entries of the last part with their new model, and one of a part that is gone stays
    assert_eq!(atlases.file(0), "m1_0002:x2 m2_0000:c5 m2_0001:d6 m1_0001:d6 m1_0000:d6");
    assert_eq!(atlases.file(1), "m2_0000:e1 m1_0001:e1 m1_0000:e1");
    let map = atlases.world.map(0);
    let new = map.entity(atlases.files[0]).unwrap().children()[4];
    assert_eq!(map.value(new, "UVOffset").unwrap(), Value::Vector2(Vector2::new(6.0, 0.5)));
    assert_eq!(map.value(new, "UVScale").unwrap(), Value::Vector2(Vector2::new(0.25, 6.0)));
    let ChangedIds::These(changed) = changes.ids else { panic!("they are known") };
    assert!(changed.contains(&new) && changed.contains(&first) && !changed.contains(&model));

    // A model without entries has no light map
    atlases.world.undo();
    atlases.run(set_field(&atlases.world.project, &[first, second], &path("ModelName"), &"m9".into()));
    assert_eq!((atlases.file(0), atlases.file(1)), ("m1_0002:x2 m2_0000:c5 m2_0001:d6".into(), "m2_0000:e1".into()));
}

#[test]
fn a_renamed_object_keeps_its_place_in_a_group() {
    let mut atlases = Atlases::new();
    let [first, spot] = atlases.ids(["m1_0000", "spot"]);
    atlases.run(rename_all(&atlases.world.project, &[first], "arch", true));
    let (groups, names) = atlases.lists();
    assert_eq!(groups, [words(["m2_0000", "arch", "spot"]), words(["m1_0001", "m2_0001"])]);
    assert_eq!(names, ["m1_0001=Stairs", "m1_0002=Gone", "arch=Arch"]);
    assert_eq!(atlases.file(0), "arch:a1 m1_0002:x2 m1_0001:a3 m1_0001:b4 m2_0000:c5 m2_0001:d6");
    assert_eq!(atlases.file(1), "m2_0000:e1 arch:f2");
    atlases.run(rename_all(&atlases.world.project, &[spot], "place", true));
    assert_eq!(atlases.lists().0[0], ["m2_0000", "arch", "place"]);
}

#[test]
fn two_parts_trade_everything_with_their_names() {
    let mut atlases = Atlases::new();
    let [first, second, other] = atlases.ids(["m1_0000", "m1_0001", "m2_0001"]);
    let names = vec![(first, "m1_0001".to_owned()), (second, "m1_0000".to_owned())];
    atlases.run(rename(&atlases.world.project, names, true));
    let (groups, names) = atlases.lists();
    assert_eq!(groups, [words(["m2_0000", "m1_0001", "spot"]), words(["m1_0000", "m2_0001"])]);
    assert_eq!(names, ["m1_0000=Stairs", "m1_0001=Arch", "m1_0002=Gone"]);
    assert_eq!(atlases.file(0), "m1_0001:a1 m1_0002:x2 m1_0000:a3 m1_0000:b4 m2_0000:c5 m2_0001:d6");
    assert_eq!(atlases.file(1), "m2_0000:e1 m1_0001:f2");
    atlases.world.undo();

    // In a circle, in the order in which one name waits for the next
    let names = [(first, "m1_0001"), (second, "m2_0001"), (other, "m1_0000")];
    let names = names.map(|(object, name)| (object, name.to_owned())).to_vec();
    atlases.run(rename(&atlases.world.project, names, true));
    assert_eq!(atlases.lists().0, [words(["m2_0000", "m1_0001", "spot"]), words(["m2_0001", "m1_0000"])]);
    assert_eq!(atlases.lists().1, ["m1_0001=Arch", "m1_0002=Gone", "m2_0001=Stairs"]);
    assert_eq!(atlases.file(0), "m1_0001:a1 m1_0002:x2 m2_0001:a3 m2_0001:b4 m2_0000:c5 m1_0000:d6");
}

/// The light atlas entry, the community name and the place in a group that already have the name aren't of the part.
#[test]
fn what_already_has_the_new_name_stays() {
    let mut atlases = Atlases::new();
    let [first, second] = atlases.ids(["m1_0000", "m1_0001"]);
    let data = atlases.world.project.parts.get_mut::<MapData>().unwrap();
    let group = MapGroupEntry { guid: "3".into(), objects: words(["m1_0002"]), ..MapGroupEntry::default() };
    data.groups.add("m10_00_00_00", group);
    let before = atlases.lists();
    atlases.run(rename_all(&atlases.world.project, &[first], "m1_0002", true));
    assert_eq!(atlases.file(0), "m1_0002:a1 m1_0002:x2 m1_0001:a3 m1_0001:b4 m2_0000:c5 m2_0001:d6");
    assert_eq!(atlases.lists().1, ["m1_0001=Stairs", "m1_0002=Arch"]);
    // Now it is on, and the entry is taken for one of the part, as nothing tells them apart
    atlases.run(rename_all(&atlases.world.project, &[first], "arch", true));
    assert_eq!(atlases.file(0), "arch:a1 arch:x2 m1_0001:a3 m1_0001:b4 m2_0000:c5 m2_0001:d6");
    atlases.world.undo();
    atlases.world.undo();
    assert_eq!(atlases.lists(), before);
    assert_eq!(atlases.lists().1, ["m1_0000=Arch", "m1_0001=Stairs", "m1_0002=Gone"]);
    assert_eq!(atlases.file(0), "m1_0000:a1 m1_0002:x2 m1_0001:a3 m1_0001:b4 m2_0000:c5 m2_0001:d6");

    // Also when several get new names
    let names = vec![(first, "m1_0001".to_owned()), (second, "m1_0002".to_owned())];
    atlases.run(rename(&atlases.world.project, names, true));
    assert_eq!(atlases.lists().1, ["m1_0001=Arch", "m1_0002=Stairs"]);
    assert_eq!(atlases.file(0), "m1_0001:a1 m1_0002:x2 m1_0002:a3 m1_0002:b4 m2_0000:c5 m2_0001:d6");
    atlases.world.undo();
    assert_eq!(atlases.lists(), before);
}

#[test]
fn a_part_gets_a_name_and_a_model_in_one_step() {
    let set = |object, field: &str, value: &str| NewValue { object, path: path(field), value: value.into() };
    for is_name_first in [true, false] {
        let mut atlases = Atlases::new();
        let [second] = atlases.ids(["m1_0001"]);
        let mut values = vec![set(second, "Name", "m2_0002"), set(second, "ModelName", "m2")];
        if !is_name_first {
            values.reverse();
        }
        atlases.run(set_fields(&atlases.world.project, values));
        assert_eq!(atlases.file(0), "m1_0000:a1 m1_0002:x2 m2_0000:c5 m2_0001:d6 m2_0002:d6");
        assert_eq!(atlases.file(1), "m2_0000:e1 m2_0002:e1 m1_0000:f2");
        atlases.world.undo();
        assert_eq!(atlases.file(0), "m1_0000:a1 m1_0002:x2 m1_0001:a3 m1_0001:b4 m2_0000:c5 m2_0001:d6");
    }
}

#[test]
fn parts_are_moved_with_their_entries() {
    let mut atlases = Atlases::new();
    let [first, second] = atlases.ids(["m1_0000", "m1_0001"]);
    let order = atlases.world.map(0).objects().to_vec();
    let options = MoveOptions { map: Some(atlases.world.maps[1]), ..MoveOptions::default() };
    // In both orders everything comes back to its place
    for objects in [[first, second], [second, first]] {
        atlases.run(move_objects(&atlases.world.project, &objects, &options));
        assert_eq!(
            (atlases.file(0), atlases.file(1)),
            ("m1_0002:x2 m2_0000:c5 m2_0001:d6".into(), "m2_0000:e1".into())
        );
        let [one, other] = objects.map(|object| atlases.world.map(1).name_of(object).into_owned());
        // The entries of the only part with the model there, each time right behind the last one
        assert_eq!(atlases.file(2), format!("m1_0007:z1 {one}:z1 {other}:z1"));
        atlases.world.undo();
        assert_eq!(atlases.world.map(0).objects(), order);
        assert_eq!(atlases.file(2), "m1_0007:z1");
    }
}

#[test]
fn an_entry_is_deleted_once() {
    let mut atlases = Atlases::new();
    let [second] = atlases.ids(["m1_0001"]);
    let entries = atlas_entries(atlases.world.map(0), "m1_0001");
    assert_eq!(entries.len(), 2);
    atlases.run(delete(&atlases.world.project, &[entries[1], second], false));
    assert_eq!(atlases.file(0), "m1_0000:a1 m1_0002:x2 m2_0000:c5 m2_0001:d6");
    atlases.world.undo();
    // One by itself, and one that the user gives to another part
    atlases.run(delete(&atlases.world.project, &entries[..1], false));
    atlases.run(set_field(&atlases.world.project, &entries[1..], &path("PartName"), &"m2_0001".into()));
    assert_eq!(atlases.file(0), "m1_0000:a1 m1_0002:x2 m2_0001:b4 m2_0000:c5 m2_0001:d6");
}

#[test]
fn copies_get_entries_and_a_group() {
    let mut atlases = Atlases::new();
    let [first, spot, other] = atlases.ids(["m1_0000", "spot", "m2_0000"]);
    let options = DuplicateOptions { group: true, ..DuplicateOptions::default() };
    let Copies { step, .. } = duplicate(&atlases.world.project, &[first, spot, other], &options).unwrap().unwrap();
    let changes = atlases.run(Ok(Some(step)));
    assert_eq!(changes.reveal.unwrap().objects.len(), 3);
    assert_eq!(atlases.lists().0[2], ["m1_0002", "spot_0001", "m2_0002"]);
    // The copy has the name that an entry of no part has already, and gets those of the last part with its model
    assert_eq!(
        atlases.file(0),
        "m1_0000:a1 m1_0002:x2 m1_0001:a3 m1_0001:b4 m1_0002:a3 m1_0002:b4 m2_0000:c5 m2_0001:d6 m2_0002:d6"
    );
    let changed = ChangedLists::unsaved(&atlases.world.project, "m10_00_00_00").unwrap();
    assert!(changed.groups.is_some() && changed.object_names.is_none());
    atlases.world.undo();
    assert_eq!(atlases.lists().0.len(), 2);

    // One group in each map that gets some. Nothing can be made while the lists are loading
    let [there] = atlases.ids(["m1_0007"]);
    let both = duplicate(&atlases.world.project, &[first, there], &options).unwrap().unwrap().step;
    both.run(&mut atlases.world.project).unwrap();
    let groups = &atlases.world.project.parts.get::<MapData>().unwrap().groups;
    assert_eq!((groups.of("m10_00_00_00").len(), groups.of("m11_00_00_00").len()), (3, 1));
    atlases.world.undo();
    let step = duplicate(&atlases.world.project, &[first], &options).unwrap().unwrap().step;
    atlases.world.project.parts.remove::<MapData>();
    let before = state(&atlases.world.project);
    assert!(step.run(&mut atlases.world.project).is_err());
    assert!(state(&atlases.world.project) == before);
}

#[test]
fn an_entry_is_added_by_hand() {
    let mut atlases = Atlases::new();
    let [first, spot, new] = atlases.ids(["m1_0000", "spot", "m2_0001"]);
    let there = atlases.world.id("m1_0007");
    let map = atlases.world.map(0);
    assert_eq!([first, spot].map(|object| can_add_atlas_entry(map, object)), [true, false]);
    let [file, second] = [atlases.files[0], atlases.files[1]];
    let entries = map.entity(file).unwrap().children().to_vec();
    assert_eq!(atlas_regions(map, second, new, 1).unwrap(), &map.entity(second).unwrap().children()[..1]);
    assert_eq!(atlas_regions(map, second, new, 2).unwrap(), [0; 0]);
    assert_eq!(atlas_regions(map, file, first, 3).unwrap(), &entries[2..3]);
    assert_eq!(atlas_regions(map, atlases.files[2], first, 1).unwrap_err().code, ErrorCode::Invalid);

    let entry = NewAtlasEntry { part: new, file: second, atlas_id: 7, region_of: None };
    let add = |project: &Project, entry: &NewAtlasEntry| add_atlas_entry(project, entry).unwrap().unwrap();
    let Added { step, objects } = add(&atlases.world.project, &entry);
    assert_eq!(atlases.run(Ok(Some(step))).reveal.unwrap().objects, objects);
    assert_eq!(atlases.file(1), "m2_0000:e1 m2_0001:e7 m1_0000:f2");
    let value = |atlases: &Atlases, field| atlases.world.value(objects[0], field);
    assert_eq!(value(&atlases, "UVOffset"), Value::Vector2(Vector2::new(0.0, 0.0)));
    assert_eq!(value(&atlases, "UVScale"), Value::Vector2(Vector2::new(1.0, 1.0)));

    // With the place in the texture, and the material, of another one
    let entry = NewAtlasEntry { part: first, file, atlas_id: 4, region_of: Some(entries[4]) };
    let Added { step, objects } = add(&atlases.world.project, &entry);
    atlases.run(Ok(Some(step)));
    assert_eq!(atlases.file(0), "m1_0000:a1 m1_0002:x2 m1_0001:a3 m1_0001:b4 m1_0000:c4 m2_0000:c5 m2_0001:d6");
    assert_eq!(atlases.world.value(objects[0], "UVOffset"), Value::Vector2(Vector2::new(5.0, 0.5)));

    let wrong = [
        NewAtlasEntry { part: spot, ..entry },
        NewAtlasEntry { part: there, ..entry },
        NewAtlasEntry { file: spot, ..entry },
        NewAtlasEntry { file: second, ..entry },
        NewAtlasEntry { region_of: Some(first), ..entry },
    ];
    for entry in wrong {
        let error = add_atlas_entry(&atlases.world.project, &entry).err().unwrap();
        assert_eq!(error.code, ErrorCode::Invalid, "{entry:?}");
    }
    assert!(add_atlas_entry(&atlases.world.project, &NewAtlasEntry { part: 99999, ..entry }).is_err());
}

#[test]
fn the_bake_is_in_the_name_of_the_file() {
    let names =
        ["m30_00_00_00_0001", "m30_00_00_00", "m30_00_00_00_12", "", "x_０００１", "_9999", "m30_00_00_00_000a"];
    assert_eq!(names.map(bake_of), ["0001", "0000", "0000", "0000", "0000", "9999", "0000"]);
}
