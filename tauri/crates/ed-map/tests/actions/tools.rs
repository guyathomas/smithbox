//! What the tools do with copies and places, where the C# is random or does it wrong.

use ed_map::entities::{Places, Transform};
use sb_io::Vector3;
use sb_maps::query_core::RandomSource;
use sb_settings::settings::RandomiseRotationDirection as Axis;

use super::*;

/// Gives these numbers, and panics when it is asked for more.
struct Given(Vec<f64>);

impl Given {
    fn new(numbers: impl IntoIterator<Item = f64>) -> Self {
        let mut numbers: Vec<_> = numbers.into_iter().collect();
        numbers.reverse();
        Self(numbers)
    }
}

impl RandomSource for Given {
    fn next_f64(&mut self) -> f64 {
        self.0.pop().expect("no more numbers are needed")
    }
}

fn vector(world: &World, object: u32, field: &str) -> [f32; 3] {
    match world.value(object, field) {
        Value::Vector3(vector) => [vector.x, vector.y, vector.z],
        other => panic!("{other:?}"),
    }
}

fn set_vector(world: &mut World, object: u32, field: &str, [x, y, z]: [f32; 3]) {
    let value = Value::Vector3(Vector3::new(x, y, z));
    world.session().edit_map_of(object).unwrap().set(object, &path(field), value).unwrap();
}

fn assert_near(found: [f32; 3], expected: [f32; 3]) {
    let near = found.iter().zip(expected).all(|(found, expected)| (found - expected).abs() < 0.001);
    assert!(near, "{found:?} instead of {expected:?}");
}

/// The offset of a map: a quarter turn around Y, and moved.
fn turn_map(world: &mut World, map: usize) {
    let root = world.map(map).root();
    set_vector(world, root, "Position", [100.0, 0.0, 10.0]);
    set_vector(world, root, "Rotation", [0.0, 90.0, 0.0]);
}

fn world_position(world: &World, object: u32) -> [f32; 3] {
    let map = world.project.parts.get::<MapSession>().unwrap().map_of(object).unwrap();
    let matrix = Places::of(&world.project, map).world_matrix(object).unwrap();
    [matrix.m41, matrix.m42, matrix.m43]
}

// ---- Random ----

#[test]
fn copies_are_turned_at_random() {
    let mut world = World::new(ProjectType::ER, &[PARTS]);
    let [a, piece, region] = world.ids(["a", "piece", "region"]);
    set_vector(&mut world, a, "Rotation", [10.0, 20.0, 30.0]);
    let turned = |world: &World, objects: &[u32], axis, range, random: &mut dyn RandomSource| {
        let options = DuplicateOptions { turn: Some(RandomTurn { axis, range }), ..DuplicateOptions::default() };
        ed_map::actions::duplicate(&world.project, objects, &options, random).unwrap().unwrap()
    };
    for (axis, expected) in
        [(Axis::X, [55.0, 20.0, 30.0]), (Axis::Y, [10.0, 65.0, 30.0]), (Axis::Z, [10.0, 20.0, 75.0])]
    {
        let Copies { step, pairs } = turned(&world, &[a], axis, 90.0, &mut Given::new([0.5]));
        world.run(step);
        assert_eq!(vector(&world, pairs[0].1, "Rotation"), expected);
        assert_eq!(vector(&world, a, "Rotation"), [10.0, 20.0, 30.0]);
        world.undo();
    }
    // Each copy gets its own angle, from 0 up to the range
    let mut random = Random::with_seed(3);
    let mut angles = Vec::new();
    for _ in 0..500 {
        let Copies { step, pairs } = turned(&world, &[a, piece, region], Axis::Y, 360.0, &mut random);
        step.run(&mut world.project).unwrap();
        for ((_, copy), old) in pairs.into_iter().zip([20.0, 0.0, 0.0]) {
            angles.push(vector(&world, copy, "Rotation")[1] - old);
        }
        world.undo();
    }
    assert!(angles.iter().all(|angle| (0.0..360.0).contains(angle)));
    for (start, end) in [(0.0, 90.0), (90.0, 180.0), (180.0, 270.0), (270.0, 360.0)] {
        let count = angles.iter().filter(|angle| (start..end).contains(*angle)).count();
        assert!((300..450).contains(&count), "{count} of 1500 from {start} to {end}");
    }

    let mut settings = Settings::default();
    assert_eq!(RandomTurn::from_settings(&settings), None);
    settings.map_editor.Toolbar_Duplicate_Randomise_Rotation = true;
    assert_eq!(DuplicateOptions::from_settings(&settings, None).turn, Some(RandomTurn { axis: Axis::Y, range: 360.0 }));
}

#[test]
fn a_scramble_uses_what_is_on() {
    let spread = |from, to| Some(Spread { from, to });
    let from =
        Transform { scale: Vector3::new(1.0, 2.0, 3.0), ..Transform::new(Vector3::new(1.0, 2.0, 3.0), Vector3::ZERO) };
    let to = |scramble: Scramble, numbers: &[f64]| {
        let mut given = Given::new(numbers.iter().copied());
        let to = scramble.apply(&from, &mut given);
        assert!(given.0.is_empty());
        to
    };
    assert_eq!(to(Scramble::default(), &[]), from);
    let position = [spread(-1.0, 3.0), None, spread(10.0, 0.0)];
    let moved = to(Scramble { position, ..Scramble::default() }, &[0.25, 0.5]);
    assert_eq!((moved.position, moved.rotation), (Vector3::new(1.0, 2.0, 8.0), from.rotation));

    let turned = to(Scramble { rotation: [None, spread(0.0, 90.0), None], ..Scramble::default() }, &[0.5]).euler();
    assert_near([turned.x, turned.y, turned.z], [0.0, 45.0_f32.to_radians(), 0.0]);

    // The scale is a new one. When it is the same for all, those that are off stay
    let scale = [None, spread(1.0, 2.0), spread(2.0, 4.0)];
    assert_eq!(to(Scramble { scale, ..Scramble::default() }, &[0.5, 0.5]).scale, Vector3::new(1.0, 1.5, 3.0));
    let same = Scramble { scale, same_scale: spread(5.0, 7.0), ..Scramble::default() };
    assert_eq!(to(same, &[0.0, 0.0, 0.5]).scale, Vector3::new(1.0, 6.0, 6.0));
    let same = Scramble { scale: [spread(5.0, 7.0); 3], ..same };
    assert_eq!(to(same, &[0.5, 0.0, 0.0]).scale, Vector3::new(6.0, 6.0, 6.0));

    // The limits are reached from both sides, but not passed
    let mut random = Random::with_seed(5);
    let scramble = Scramble { position: [spread(-2.0, 2.0), None, None], ..Scramble::default() };
    let found: Vec<_> = (0..2000).map(|_| scramble.apply(&from, &mut random).position.x - from.position.x).collect();
    assert!(found.iter().all(|x| (-2.0..2.0).contains(x)));
    let middle = found.iter().sum::<f32>() / 2000.0;
    assert!(middle.abs() < 0.1 && found.iter().any(|x| *x < -1.95) && found.iter().any(|x| *x > 1.95), "{middle}");
}

#[test]
fn what_has_no_place_is_not_scrambled() {
    let mut world = World::new(ProjectType::ER, &[ROUTES]);
    let [first, route] = [world.id("first"), world.map(0).objects()[4]];
    let scramble = Scramble { position: [Some(Spread { from: 1.0, to: 1.0 }); 3], ..Scramble::default() };
    let options = ReplicateOptions { scramble: Some(scramble), pattern: Pattern::Group { count: 2 }, ..replicas() };
    let Copies { step, pairs } =
        replicate(&world.project, &[route, first], &options, &mut Random::new()).unwrap().unwrap();
    world.run(step);
    assert_eq!(pairs.iter().map(|(original, _)| *original).collect::<Vec<_>>(), [route, first, route, first]);
    for (_, copy) in [pairs[1], pairs[3]] {
        assert_eq!(vector(&world, copy, "Position"), [1.0; 3]);
    }
}

// ---- Patterns ----

fn replicas() -> ReplicateOptions {
    ReplicateOptions { scramble: None, ..ReplicateOptions::from_settings(&Settings::default()) }
}

#[test]
fn a_pattern_has_a_place_for_each_copy() {
    let places = |pattern: Pattern| {
        let place = |index| pattern.position(Vector3::new(10.0, 1.0, 0.0), index);
        (0..pattern.count()).map(place).map(|place| (place.x, place.z)).collect::<Vec<_>>()
    };
    // Along the four sides, and no corner twice
    let square = places(Pattern::Square { per_side: 2, width: 4.0, depth: 6.0 });
    assert_eq!(square, [(6.0, 0.0), (8.0, 0.0), (6.0, 3.0), (6.0, 6.0), (8.0, 6.0), (10.0, 6.0), (10.0, 3.0)]);
    let square = places(Pattern::Square { per_side: 30, width: 4.0, depth: 6.0 });
    assert!(square.iter().all(|(x, z)| (6.0..=10.0).contains(x) && (0.0..=6.0).contains(z)));
    let different: HashSet<_> = square.iter().map(|(x, z)| (x.to_bits(), z.to_bits())).collect();
    assert_eq!((square.len(), different.len()), (119, 119));
    assert!(!square.contains(&(10.0, 0.0)));

    // Numbers that make no sense
    let empty = [
        Pattern::Square { per_side: 0, width: 1.0, depth: 1.0 },
        Pattern::Circle { count: 0, radius: 1.0 },
        Pattern::Line { count: 0, distance: 1, axes: [true; 3] },
        Pattern::Group { count: 0 },
    ];
    for pattern in empty {
        assert_eq!(places(pattern), [], "{pattern:?}");
        pattern.position(Vector3::ZERO, 7);
    }
    Pattern::Line { count: u32::MAX, distance: i32::MAX, axes: [true; 3] }.position(Vector3::ZERO, u32::MAX);
    Pattern::Square { per_side: u32::MAX, width: 1.0, depth: 1.0 }.position(Vector3::ZERO, u32::MAX);

    let mut settings = Settings::default();
    let tool = &mut settings.map_editor;
    (tool.Replicator_Mode_Group, tool.Replicator_Mode_Circle, tool.Replicator_Circle_Size) = (false, true, -3);
    assert_eq!(Pattern::from_settings(&settings).count(), 0);
    let world = World::new(ProjectType::ER, &[PARTS]);
    let options = ReplicateOptions::from_settings(&settings);
    let nothing = replicate(&world.project, &[world.id("a")], &options, &mut Random::new()).unwrap();
    assert!(nothing.is_none());
}

/// The C# goes around one square with all of them, and leaves those of Dark Souls II where they are.
#[test]
fn every_object_has_the_pattern_around_itself() {
    for game in [ProjectType::DS2S, ProjectType::ER] {
        let mut world = World::new(game, &["Part|MapPiece|a\nPart|MapPiece|b", "Part|MapPiece|far"]);
        let [a, b] = world.ids(["a", "b"]);
        set_vector(&mut world, b, "Position", [100.0, 5.0, 0.0]);
        let pattern = Pattern::Square { per_side: 1, width: 4.0, depth: 6.0 };
        let options = ReplicateOptions { pattern, ..replicas() };
        let make = |world: &World, options: &ReplicateOptions| {
            replicate(&world.project, &[a, b], options, &mut Random::new()).unwrap().unwrap()
        };
        let Copies { step, pairs } = make(&world, &options);
        world.run(step);
        let places = |of: u32| {
            let own = pairs.iter().filter(|(original, _)| *original == of);
            own.map(|(_, copy)| vector(&world, *copy, "Position")).collect::<Vec<_>>()
        };
        assert_eq!(places(a), [[-4.0, 0.0, 0.0], [-4.0, 0.0, 6.0], [0.0, 0.0, 6.0]], "{game:?}");
        assert_eq!(places(b), [[96.0, 5.0, 0.0], [96.0, 5.0, 6.0], [100.0, 5.0, 6.0]], "{game:?}");
        world.undo();

        let options = ReplicateOptions { map: Some(world.maps[1]), ..options };
        let Copies { step, pairs } = make(&world, &options);
        world.run(step);
        let names: Vec<_> = pairs.iter().map(|(_, copy)| world.map(1).name_of(*copy)).collect();
        assert_eq!(names, ["a_0001", "b_0001", "a_0002", "b_0002", "a_0003", "b_0003"]);
        assert_eq!((world.map(0).objects().len(), world.map(1).objects().len()), (2, 7));
    }
}

#[test]
fn copies_of_a_round_refer_to_each_other() {
    let mut world = World::new(ProjectType::ER, &[ROUTES]);
    let [first, route] = [world.id("first"), world.map(0).objects()[4]];
    let options = ReplicateOptions { pattern: Pattern::Group { count: 2 }, ..replicas() };
    let made = replicate(&world.project, &[first, route], &options, &mut Random::new()).unwrap().unwrap();
    assert_eq!(made.step.describe().name, "Replicate 2 objects");
    let pairs = made.pairs.clone();
    world.run(made.step);
    for round in pairs.chunks(2) {
        let route = world.map(0).name_of(round[1].1).into_owned();
        assert_eq!(world.value(round[0].1, "WalkRouteName"), route.as_str().into());
    }
    assert_eq!(world.value(first, "WalkRouteName"), "route".into());
}

// ---- Numbers ----

/// The C# changes none of these objects, or throws.
#[test]
fn groups_are_cleared_and_set_in_every_game() {
    let games = [ProjectType::SDT, ProjectType::ER, ProjectType::NR, ProjectType::AC6, ProjectType::DB_NT];
    for game in games {
        let mut world = World::new(game, &["Part|Enemy|enemy\nRegion|Other|region\nEvent|Other|event"]);
        let objects = world.ids(["enemy", "region", "event"]);
        let field = |world: &World, object| {
            let map = world.map(0);
            let fields = ["EntityGroupIDs", "EntityGroups", "EntityData.EntityGroupIDs"];
            fields.into_iter().find(|field| map.value(object, field).is_ok())
        };
        let with_groups: Vec<_> = objects.into_iter().filter(|object| field(&world, *object).is_some()).collect();
        assert!(with_groups.contains(&objects[0]), "{game:?}");
        let groups = |world: &World, object: u32| {
            let value = world.value(object, field(world, object).unwrap());
            (0..3).map(|index| value.item(index).unwrap().as_integer().unwrap()).collect::<Vec<_>>()
        };
        let empty = groups(&world, objects[0])[0];
        for object in &with_groups {
            let field = field(&world, *object).unwrap();
            for index in 0..value_len(&world, *object, field) {
                world.set(*object, &format!("{field}[{index}]"), &if index == 0 { 7 } else { empty }.to_string());
            }
        }
        let made = |world: &mut World, ids: IdOptions| {
            let options = DuplicateOptions { ids, ..DuplicateOptions::default() };
            let Copies { step, pairs } = duplicate(&world.project, &with_groups, &options).unwrap().unwrap();
            world.run(step);
            let found = pairs.iter().map(|(_, copy)| groups(world, *copy)).collect::<Vec<_>>();
            world.undo();
            found
        };
        let set = IdOptions { group_id: Some(1234), ..IdOptions::default() };
        for found in made(&mut world, set) {
            assert_eq!(found, [7, 1234, empty], "{game:?}");
        }
        let clear = IdOptions { clear_group_ids: true, ..IdOptions::default() };
        for found in made(&mut world, clear) {
            assert_eq!(found, [0, 0, 0], "{game:?}");
        }
    }
}

fn value_len(world: &World, object: u32, field: &str) -> usize {
    world.value(object, field).len().unwrap()
}

#[test]
fn there_can_be_no_free_number() {
    let world = World::named(new_shared(), ProjectType::AC6, [("m01_00_00_00".into(), "Part|Enemy|a")]);
    let mut used = UsedIds::of(world.map(0));
    let ids: HashSet<_> = (0..9899).map(|_| used.entity_id(5000)).collect();
    assert_eq!((ids.len(), ids.iter().min(), ids.iter().max()), (9899, Some(&100), Some(&9998)));
    assert_eq!((used.entity_id(5000), used.entity_id(0), used.entity_id(-1)), (0, 0, -1));

    // The name of such a map says nothing about its numbers, and the C# throws
    for name in ["test", "m", "", "m10", "m10_é_00_00", "m999999999999_10_00_00"] {
        let world = World::named(new_shared(), ProjectType::DS3, [(name.into(), "Part|Enemy|a")]);
        let made = UsedIds::of(world.map(0)).entity_id(20_000);
        assert!((0..9999).contains(&made), "{name}: {made}");
    }
}

// ---- Places ----

#[test]
fn objects_are_put_in_places() {
    let mut world = World::new(ProjectType::ER, &[ROUTES, PARTS]);
    turn_map(&mut world, 0);
    let [first, second, spot, route] =
        world.map(0).objects()[..5].try_into().map(|[a, b, _, d, e]: [u32; 5]| [a, b, d, e]).unwrap();
    let to =
        Transform { scale: Vector3::new(2.0, 2.0, 2.0), ..Transform::new(Vector3::new(1.0, 2.0, 3.0), Vector3::ZERO) };
    let all = [(first, to), (spot, to), (route, to)];
    let step = set_transforms(&world.project, &all, false).unwrap().unwrap();
    let changed = world.run(step).applied;
    assert_eq!(changed.ids, ChangedIds::These(vec![first, spot]));
    assert_eq!((vector(&world, first, "Position"), vector(&world, first, "Scale")), ([1.0, 2.0, 3.0], [1.0; 3]));
    assert!(set_transforms(&world.project, &all, false).unwrap().is_none());
    let step = set_transforms(&world.project, &all[..1], true).unwrap().unwrap();
    world.run(step);
    assert_eq!(vector(&world, first, "Scale"), [2.0; 3]);

    // They stay in the world when the map is turned back
    let map = world.map(0);
    let places = Places::of(&world.project, map);
    let old = [first, spot].map(|object| (object, places.parent_world(object).unwrap()));
    let before = [first, spot].map(|object| world_position(&world, object));
    let root = map.root();
    assert!(keep_world(&world.project, &old).unwrap().is_none());
    set_vector(&mut world, root, "Rotation", [0.0; 3]);
    let step = keep_world(&world.project, &old).unwrap().unwrap();
    world.run(step);
    for (object, before) in [first, spot].into_iter().zip(before) {
        assert_near(world_position(&world, object), before);
    }

    // By the middle of their positions, or of what is drawn of them
    set_vector(&mut world, second, "Position", [3.0, 2.0, 3.0]);
    set_vector(&mut world, first, "Position", [1.0, 2.0, 3.0]);
    let point = Vector3::new(100.0, 0.0, 10.0);
    let step = move_to_point(&world.project, &[first, second, route], None, point).unwrap().unwrap();
    world.run(step);
    assert_near(vector(&world, first, "Position"), [-1.0, 0.0, 0.0]);
    assert_near(vector(&world, second, "Position"), [1.0, 0.0, 0.0]);
    let center = Some(Vector3::new(101.0, 5.0, 10.0));
    let step = move_to_point(&world.project, &[first, second], center, point).unwrap().unwrap();
    world.run(step);
    assert_near(vector(&world, first, "Position"), [-2.0, -5.0, 0.0]);
    assert_near(vector(&world, second, "Position"), [0.0, -5.0, 0.0]);
    assert!(move_to_point(&world.project, &[route], None, point).unwrap().is_none());
    assert!(move_to_point(&world.project, &[], None, point).unwrap().is_none());
}

#[test]
fn objects_without_their_params_are_left_alone() {
    let mut world = World::new(ProjectType::DS2S, &["Part|MapPiece|a"]);
    let (map, piece) = (world.maps[0], world.id("a"));
    let id = world.project.new_id();
    let mut edit = world.session().edit(map).unwrap();
    let data = EntityData::Rows { row: 1, location: Some(2) };
    let (parent, index) = (edit.map().root(), edit.map().objects().len());
    let child_index = edit.map().entity(parent).unwrap().children().len();
    let kind = EntityKind::DS2Generator;
    edit.insert(vec![Placed { id, index, parent, child_index, kind, data }]).unwrap();
    let before = state(&world.project);
    let project = &world.project;
    let objects = [piece, id];
    let to = objects.map(|object| (object, Transform::new(Vector3::ONE, Vector3::ZERO)));
    let point = Vector3::ONE;
    // Nobody knows where they are
    assert!(set_transforms(project, &to[1..], false).unwrap().is_none());
    assert!(move_to_point(project, &objects[1..], None, point).unwrap().is_none());
    let refused = |step: Result<bool>| assert_eq!(step.unwrap_err().code, ErrorCode::NotLoaded);
    refused(duplicate(project, &objects, &DuplicateOptions::default()).map(|copies| copies.is_some()));
    refused(replicate(project, &objects, &replicas(), &mut Random::new()).map(|copies| copies.is_some()));
    refused(copy_objects(project, &objects).map(|copied| copied.is_empty()));
    assert!(state(&world.project) == before);
}

#[test]
fn a_new_object_goes_to_a_point() {
    let mut world = World::new(ProjectType::ER, &[PARTS]);
    turn_map(&mut world, 0);
    for (kind, class) in [(EntityKind::Part, "Asset"), (EntityKind::Region, "Other"), (EntityKind::Event, "Other")] {
        let object = new_object(world.map(0), kind, class).unwrap();
        let point = Some(Vector3::new(1.0, 2.0, 3.0));
        let added = create(&world.project, world.maps[0], object, Vec::new(), None, point).unwrap().unwrap();
        world.run(added.step);
        if kind != EntityKind::Event {
            assert_near(world_position(&world, added.objects[0]), [1.0, 2.0, 3.0]);
        }
    }
}

// ---- Copies ----

#[test]
fn a_variation_has_other_values() {
    let mut world = World::new(ProjectType::ER, &[PARTS]);
    let [a, b] = world.ids(["a", "b"]);
    let options = DuplicateOptions::default();
    let copies = duplicate(&world.project, &[a, b], &options).unwrap().unwrap();
    let values = |original: u32| {
        let model = if original == a { "c1000" } else { "c2000" };
        vec![(path("ModelName"), model.into()), (path("EntityID"), Value::I64(5))]
    };
    let Copies { step, pairs } = copies.with_values(values);
    let step = step.described(Description::new("Variation"));
    let reports = world.run(step);
    assert_eq!(world.project.steps(history(VIEW)).undo[0].name, "Variation");
    assert_eq!(reports.applied.reveal.unwrap().objects, [pairs[0].1, pairs[1].1]);
    let models = pairs.iter().map(|(_, copy)| world.value(*copy, "ModelName")).collect::<Vec<_>>();
    assert_eq!(models, ["c1000".into(), "c2000".into()]);
    assert_eq!((world.value(a, "ModelName"), world.value(a, "EntityID").as_integer()), (Value::Null, Some(0)));

    let copies = duplicate(&world.project, &[a], &options).unwrap().unwrap();
    let before = state(&world.project);
    let wrong = copies.with_values(|_| vec![(path("Nothing"), Value::I64(1))]);
    assert!(wrong.step.run(&mut world.project).is_err());
    assert!(state(&world.project) == before);
}

#[test]
fn pasted_objects_go_where_the_user_wants_them() {
    let mut world = World::new(ProjectType::ER, &[PARTS, "Part|Enemy|c"]);
    let [a, b] = world.ids(["a", "b"]);
    set_vector(&mut world, a, "Position", [1.0, 2.0, 3.0]);
    set_vector(&mut world, b, "Position", [3.0, 2.0, 5.0]);
    world.set(a, "EntityID", "11000003");
    turn_map(&mut world, 1);
    let copied = copy_objects(&world.project, &[a, b]).unwrap();
    assert_eq!((copied.len(), copied.maps()), (2, vec!["m10_00_00_00"]));
    let pasted = |world: &mut World, options: &PasteOptions| {
        let Added { step, objects } =
            ed_map::actions::paste(&world.project, &copied, world.maps[1], options, &mut Given::new([]))
                .unwrap()
                .unwrap();
        world.run(step);
        objects
    };
    let objects = pasted(&mut world, &PasteOptions::default());
    assert_eq!(vector(&world, objects[0], "Position"), [1.0, 2.0, 3.0]);
    assert_eq!(world.value(objects[0], "EntityID").as_integer(), Some(11_000_003));

    let objects = pasted(&mut world, &PasteOptions { keep_world: true, ..PasteOptions::default() });
    assert_near(world_position(&world, objects[0]), [1.0, 2.0, 3.0]);
    assert_near(world_position(&world, objects[1]), [3.0, 2.0, 5.0]);

    // The point counts, not where they were
    let ids = IdOptions { unique_entity_ids: true, ..IdOptions::default() };
    let at = Some(Vector3::new(50.0, 0.0, 0.0));
    let objects = pasted(&mut world, &PasteOptions { at, keep_world: true, ids, ..PasteOptions::default() });
    let [one, other] = [objects[0], objects[1]].map(|object| world_position(&world, object));
    assert_near([(one[0] + other[0]) / 2.0, (one[1] + other[1]) / 2.0, (one[2] + other[2]) / 2.0], [50.0, 0.0, 0.0]);
    // Those that were pasted before have the number of the original
    assert_eq!(world.value(objects[0], "EntityID").as_integer(), Some(11_000_004));

    let orb = Some(Vector3::ONE);
    let mut settings = Settings::default();
    settings.map_editor.MapEditor_Paste_At_Placement_Orb = false;
    assert_eq!(PasteOptions::from_settings(&settings, orb).at, None);
    settings.map_editor.MapEditor_Paste_At_Placement_Orb = true;
    assert_eq!(PasteOptions::from_settings(&settings, orb).at, orb);
}

#[test]
fn objects_are_pasted_back_into_their_maps() {
    let mut world = World::new(ProjectType::ER, &["Part|Enemy|a", "Part|Enemy|b", "Part|Enemy|c", "Part|Enemy|d"]);
    let objects = world.ids(["a", "b", "c", "d"]);
    // One map is in another view, and one is closed
    let info =
        MapInfo { name: "m20_00_00_00".into(), alias: String::new(), path: VfsPath::new("/map/m20.msb.dcx").unwrap() };
    let file = map_file(ProjectType::ER, &["Part|Enemy|e"]);
    let there = MapSession::open(&mut world.project, info, 1, file, Node::default()).unwrap();
    world.maps.push(there);
    let other = world.map(4).objects()[0];
    let [a, b, c, d] = objects;
    let copied = copy_objects(&world.project, &[a, other, b, c, d, a]).unwrap();
    let before = state(&world.project);
    MapSession::close(&mut world.project, world.maps[3]).unwrap();
    let options = PasteOptions { at: Some(Vector3::new(7.0, 0.0, 0.0)), ..PasteOptions::default() };
    let PastedBack { steps, skipped } = paste_back(&world.project, &copied, &options, &mut Random::new()).unwrap();
    assert_eq!((steps.len(), skipped), (2, 1));
    let names = steps.iter().map(|added| added.step.describe().name).collect::<Vec<_>>();
    assert_eq!(names, ["Paste 3 objects into source maps", "Paste e into source maps"]);
    assert_eq!([steps[0].step.history(), steps[1].step.history()], [history(0), history(1)]);
    let made: Vec<_> = steps.iter().map(|added| added.objects.clone()).collect();
    for Added { step, .. } in steps {
        world.run(step);
    }
    // Those of each map have their middle at the point
    for object in made.concat() {
        assert_eq!(vector(&world, object, "Position"), [7.0, 0.0, 0.0]);
    }
    let texts = [0, 1, 2, 4].map(|map| world.map(map).objects().len());
    assert_eq!(texts, [2, 2, 2, 2]);
    assert!(state(&world.project) != before);
}

/// What a tool does for the user must not make him wait.
#[test]
fn thousands_of_copies_get_numbers_of_their_own() {
    let mut text = String::new();
    for index in 0..5000 {
        text.push_str(&format!("Part|Asset|AEG001_001_{index:04}|ModelName=AEG001_001\n"));
    }
    let mut world = World::new(ProjectType::ER, &[&text]);
    let objects = world.map(0).objects().to_vec();
    for object in &objects {
        world.set(*object, "EntityID", "10000001");
    }
    let ids = IdOptions {
        unique_entity_ids: true,
        unique_instance_ids: true,
        own_part_names: true,
        group_id: Some(5),
        ..IdOptions::default()
    };
    let options = DuplicateOptions { ids, ..DuplicateOptions::default() };
    let start = std::time::Instant::now();
    let Copies { step, pairs } = duplicate(&world.project, &objects, &options).unwrap().unwrap();
    step.run(&mut world.project).unwrap();
    let time = start.elapsed();
    let different = |field: &str| {
        let ids: BTreeSet<_> = pairs.iter().map(|(_, copy)| world.value(*copy, field).as_integer().unwrap()).collect();
        (ids.len(), *ids.first().unwrap(), *ids.last().unwrap())
    };
    assert_eq!(different("EntityID"), (5000, 10_000_002, 10_005_001));
    assert_eq!(different("InstanceID").0, 5000);
    eprintln!("5000 copies with numbers of their own take {time:?}");
    assert!(time.as_secs() < 3, "{time:?}");
}

// ---- Commands ----

#[test]
fn copies_are_made_by_command() {
    let page = Page::new();
    let first = page.id("first");
    let count = |map| page.map(map, |map| map.objects().len());
    let settings = |change: &dyn Fn(&mut Settings)| {
        page.host.shared.update::<Settings, _>(|settings| change(settings));
    };
    settings(&|all| {
        let tool = &mut all.map_editor;
        (tool.Replicator_Mode_Group, tool.Replicator_Mode_Line, tool.Replicator_Line_Clone_Amount) = (false, true, 4);
        tool.SavedPosition = sb_settings::Vector3 { x: 1.0, y: 2.0, z: 3.0 };
    });
    let before = count(0);
    assert_eq!(page.run("map/object/replicate", json!({ "objects": [first] })), "Replicate first");
    assert_eq!(count(0), before + 4);
    page.undo();

    let saved = |value: &str| json!({ "objects": [first], "value": value });
    page.run("map/object/apply-saved", saved("Position"));
    let position = || page.map(0, |map| map.value(first, "Position")).unwrap();
    assert_eq!(position(), Value::Vector3(Vector3::new(1.0, 2.0, 3.0)));
    assert_eq!(page.call("map/object/apply-saved", saved("Position")).unwrap(), Json::Null);
    assert!(page.call("map/object/apply-saved", saved("Other")).is_err());

    // Copy and paste
    let nothing = json!({ "count": 0, "text": "0 objects", "maps": [], "open": [] });
    assert_eq!(page.call("map/object/copied", Json::Null).unwrap(), nothing);
    let paste = |at: Json| json!({ "map": page.maps[1], "at": at });
    assert_eq!(page.call("map/object/paste", paste(Json::Null)).unwrap(), Json::Null);
    let copied = page.call("map/object/copy", json!({ "objects": [first, page.routes[0]] })).unwrap();
    let expected = json!({ "count": 2, "text": "2 objects", "maps": ["m10_00_00_00"], "open": [page.maps[0]] });
    assert_eq!(copied, expected);
    // Nothing is selected
    assert_eq!(page.call("map/object/copy", json!({ "objects": [] })).unwrap(), expected);
    assert_eq!(page.call("map/object/copied", Json::Null).unwrap(), expected);
    assert_eq!(page.run("map/object/paste", paste(json!([5.0, 0.0, 0.0]))), "Paste 2 objects into m11_00_00_00");
    let pasted = page.map(1, |map| map.objects().iter().find_map(|id| map.value(*id, "Position").ok()));
    assert_eq!(pasted, Some(Value::Vector3(Vector3::new(5.0, 0.0, 0.0))));
    page.undo();

    let back = page.call("map/object/paste-back", json!({ "at": null })).unwrap();
    assert_eq!((back["changes"].as_array().unwrap().len(), &back["warning"]), (1, &Json::Null));
    assert_eq!(count(0), before + 2);
    page.undo();
    page.host.edit_project(page.id, |project| MapSession::close(project, page.maps[0])).unwrap();
    let back = page.call("map/object/paste-back", json!({ "at": null })).unwrap();
    assert_eq!(back["changes"], json!([]));
    assert!(back["warning"].as_str().unwrap().contains('2'), "{back}");
    let copied = page.call("map/object/copied", Json::Null).unwrap();
    assert_eq!((&copied["count"], &copied["open"]), (&json!(2), &json!([])));
}

#[test]
fn light_atlas_entries_are_added_by_command() {
    let page = Page::with(
        ProjectType::DS3,
        &["Part|MapPiece|m1_0000|ModelName=m1\nPart|MapPiece|m1_0001|ModelName=m1\nPart|Enemy|c"],
        |world| {
            let entry = |part: &str, id| super::copies::entry(part, "stone", id);
            super::copies::add_atlas(world, 0, "m10_00_00_00_0000", &[entry("m1_0000", 3)]);
            super::copies::add_atlas(world, 0, "m10_00_00_00_0001", &[]);
        },
    );
    let [one, other, enemy] = ["m1_0000", "m1_0001", "c"].map(|name| page.id(name));
    let files = |part: u32| page.call("map/light-atlas/files", json!({ "part": part })).unwrap();
    let nodes = page.map(0, |map| atlas_files(map).collect::<Vec<_>>());
    let file = |index: usize, bake: &str, has: bool| {
        let name = format!("m10_00_00_00_{bake}");
        json!({ "node": nodes[index], "name": name, "bake": bake, "hasEntry": has })
    };
    assert_eq!(files(one), json!([file(0, "0000", true), file(1, "0001", false)]));
    assert_eq!(files(other), json!([file(0, "0000", false), file(1, "0001", false)]));
    assert_eq!(files(enemy), json!([]));
    let regions = |id: i32| {
        page.call("map/light-atlas/regions", json!({ "part": other, "file": nodes[0], "atlasId": id })).unwrap()
    };
    let entry = page.map(0, |map| map.entity(nodes[0]).unwrap().children()[0]);
    assert_eq!(
        regions(3),
        json!([{ "entry": entry, "partName": "m1_0000", "offset": [0.0, 0.0], "scale": [1.0, 1.0] }])
    );
    assert_eq!(regions(4), json!([]));
    let stale = json!({ "part": other, "model": "m2", "file": nodes[0], "atlasId": 3, "regionOf": entry });
    assert_eq!(page.call("map/light-atlas/add-entry", stale).unwrap_err().code, ErrorCode::Conflict);
    let add = json!({ "part": other, "file": nodes[0], "atlasId": 3, "regionOf": entry });
    assert_eq!(page.run("map/light-atlas/add-entry", add), "Add (unnamed)");
    assert_eq!(files(other), json!([file(0, "0000", true), file(1, "0001", false)]));
    page.undo();
    assert_eq!(files(other)[0]["hasEntry"], json!(false));
    let wrong = json!({ "part": enemy, "file": nodes[0], "atlasId": 3, "regionOf": null });
    assert_eq!(page.call("map/light-atlas/add-entry", wrong).unwrap_err().code, ErrorCode::Invalid);
}
