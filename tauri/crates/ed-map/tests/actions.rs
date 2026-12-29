//! `tests/fixtures/actions` is made by `parity-app/Generators/MapActions.cs`: what the C# makes of names, of references
//! and of small maps of every game. An object is a text there: `list|class|name|field=reference|...`.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use ed_map::actions::*;
use ed_map::entities::{references_from, references_to, Use};
use ed_map::session::*;
use sb_contract::list::SelectMode;
use sb_contract::*;
use sb_edit::testing::{assert_undo, Reports};
use sb_edit::Edit;
use sb_fields::{FieldPath, FieldType, ObjectValue, Value};
use sb_maps::meta::{MapData, MapGroupEntry};
use sb_maps::query_core::Random;
use sb_maps::read::{MapEntry, MapFile, MapInfo};
use sb_msb::{Entry, MsbParam};
use sb_project::vfs::{english, OpenOptions, ProjectFiles, VfsPath};
use sb_settings::Settings;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value as Json};

#[path = "actions/atlases.rs"]
mod atlases;
#[path = "actions/copies.rs"]
mod copies;
#[path = "actions/tools.rs"]
mod tools;

const VIEW: u32 = 0;

#[test]
fn bindings_are_current() {
    assert_bindings("ed-map/actions", ed_map::actions::register);
}

// ---- Maps ----

/// The texts and settings of a new installation.
fn new_shared() -> Shared {
    let shared = Shared::default();
    sb_settings::load_from(&shared, &std::env::temp_dir().join("smithbox-without-settings"));
    shared
}

fn path(text: &str) -> FieldPath {
    text.parse().unwrap()
}

/// A project with open maps, `m10_00_00_00` and up.
struct World {
    game: ProjectType,
    project: Project,
    maps: Vec<DocId>,
}

impl World {
    fn new(game: ProjectType, maps: &[&str]) -> Self {
        static SHARED: LazyLock<Shared> = LazyLock::new(new_shared);
        Self::with(SHARED.clone(), game, maps)
    }

    /// For a test that changes the settings.
    fn with(shared: Shared, game: ProjectType, maps: &[&str]) -> Self {
        let maps = (10..).zip(maps).map(|(number, objects)| (format!("m{number}_00_00_00"), *objects));
        Self::named(shared, game, maps)
    }

    fn named<'a>(shared: Shared, game: ProjectType, maps: impl IntoIterator<Item = (String, &'a str)>) -> Self {
        let mut project = Project::new(ProjectId(1), shared);
        project.parts.insert(MapSession::default());
        project.parts.insert(MapViews::default());
        let mut world = Self { game, project, maps: Vec::new() };
        for (name, objects) in maps {
            let path = VfsPath::new(&format!("/map/{name}.msb.dcx")).unwrap();
            let info = MapInfo { name, alias: String::new(), path };
            let lines: Vec<_> = objects.lines().collect();
            let file = map_file(game, &lines);
            let id = MapSession::open(&mut world.project, info, VIEW, file, Node::default()).unwrap();
            let objects = world.map_of(id).objects().to_vec();
            for (object, line) in objects.into_iter().zip(lines) {
                for field in line.split('|').skip(3) {
                    let (field, text) = field.split_once('=').unwrap();
                    set_reference(world.session().edit(id).unwrap(), object, field, text);
                }
            }
            world.maps.push(id);
        }
        world
    }

    fn session(&mut self) -> &mut MapSession {
        self.project.parts.get_mut().unwrap()
    }

    fn map_of(&self, id: DocId) -> &OpenMap {
        self.project.parts.get::<MapSession>().unwrap().map(id).unwrap()
    }

    fn map(&self, index: usize) -> &OpenMap {
        self.map_of(self.maps[index])
    }

    /// The first object with a name, in any of the maps.
    fn id(&self, name: &str) -> u32 {
        let maps = self.project.parts.get::<MapSession>().unwrap().maps();
        let all = maps.iter().flat_map(|map| map.objects().iter().map(move |id| (map, *id)));
        all.into_iter().find(|(map, id)| map.name_of(*id) == name).unwrap_or_else(|| panic!("no object {name}")).1
    }

    fn ids<const N: usize>(&self, names: [&str; N]) -> [u32; N] {
        names.map(|name| self.id(name))
    }

    fn texts(&self, index: usize) -> Vec<String> {
        let map = self.map(index);
        map.objects().iter().map(|id| text(map, *id)).collect()
    }

    fn value(&self, object: u32, path: &str) -> Value {
        self.project.parts.get::<MapSession>().unwrap().map_of(object).unwrap().value(object, path).unwrap()
    }

    /// Sets a field from its text.
    fn set(&mut self, object: u32, field: &str, text: &str) {
        let value = text.parse().map_or_else(|_| text.into(), Value::I64);
        self.session().edit_map_of(object).unwrap().set(object, &path(field), value).unwrap();
    }

    /// Does, undoes and redoes a step, and compares everything about the maps. It stays done.
    fn run(&mut self, step: MapStep) -> Reports {
        let history = step.history();
        assert_undo(&mut self.project, history, Box::new(step), state)
    }

    fn undo(&mut self) -> Changes {
        self.project.undo(history(VIEW)).unwrap().unwrap()
    }
}

fn state(project: &Project) -> impl PartialEq + std::fmt::Debug {
    project.parts.get::<MapSession>().unwrap().maps().iter().map(OpenMap::state).collect::<Vec<_>>()
}

/// The entries without their references.
fn map_file(game: ProjectType, lines: &[&str]) -> MapFile {
    let mut file = MapFile::new(game).unwrap();
    for line in lines {
        let mut words = line.split('|');
        let [list, class, name] = [(); 3].map(|()| words.next().unwrap());
        let list: &mut dyn MsbParam = match list {
            "Part" => file.parts_mut(),
            "Region" => file.regions_mut(),
            _ => file.events_mut(),
        };
        let kind = list.kinds().iter().position(|kind| kind.name == class).unwrap_or_else(|| panic!("{class}"));
        let ty = list.describe_kind(kind).unwrap();
        let index = list.len();
        list.insert(index, &ObjectValue::new(ty)).unwrap();
        list.entry_mut(index).unwrap().set_name(name.into());
    }
    file
}

/// Some references are in lists, which get an item then.
fn set_reference(mut edit: MapEdit, object: u32, field: &str, text: &str) {
    if let Some((list, index)) = field.strip_suffix(']').and_then(|field| field.split_once('[')) {
        let index: usize = index.parse().unwrap();
        while edit.map().value(object, list).unwrap().len().unwrap() <= index {
            let count = edit.map().value(object, list).unwrap().len().unwrap();
            edit.insert_item(object, &path(list), count, Some("".into())).unwrap();
        }
    }
    edit.set(object, &path(field), text.into()).unwrap();
}

/// As the generator has it. It reads the reference fields on its own, not with what is tested.
fn text(map: &OpenMap, object: u32) -> String {
    let entity = map.entity(object).unwrap();
    entry_text(entity.kind(), entity.entry().unwrap())
}

fn entry_text(kind: EntityKind, entry: &dyn MapEntry) -> String {
    let mut words = vec![format!("{kind:?}"), entry.kind().name.to_owned(), entry.name().to_owned()];
    let ty = entry.object_type();
    for (index, field) in ty.visible().filter(|(_, field)| field.attribute("MSBReference").is_some()) {
        match entry.get_at(index).unwrap() {
            Value::Array(items) => {
                let items = items.iter().enumerate().filter_map(|(index, item)| Some((index, item.as_str()?)));
                let items = items.filter(|(_, text)| !text.is_empty());
                words.extend(items.map(|(index, text)| format!("{}[{index}]={text}", field.name)));
            }
            Value::String(text) if !text.is_empty() => words.push(format!("{}={text}", field.name)),
            _ => {}
        }
    }
    sorted_lines(&words.join("|")).remove(0)
}

/// The lines with the references of each object by name. In the C# those of its own class come first.
fn sorted_lines(text: &str) -> Vec<String> {
    let sorted = |line: &str| {
        let (mut references, mut words): (Vec<_>, Vec<_>) = line.split('|').partition(|word| word.contains('='));
        references.sort_unstable();
        words.append(&mut references);
        words.join("|")
    };
    text.lines().map(sorted).collect()
}

fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/actions").join(format!("{name}.json"));
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn game(name: &str) -> ProjectType {
    ProjectType::GAMES.into_iter().find(|game| format!("{game:?}") == name).unwrap()
}

fn numbers(text: &str) -> Vec<usize> {
    text.split_whitespace().map(|number| number.parse().unwrap()).collect()
}

fn lines(text: &str) -> Vec<&str> {
    text.lines().collect()
}

/// Nothing is random by default.
fn duplicate(project: &Project, objects: &[u32], options: &DuplicateOptions) -> Result<Option<Copies>> {
    ed_map::actions::duplicate(project, objects, options, &mut Random::with_seed(1))
}

fn paste(project: &Project, copied: &CopiedObjects, map: DocId) -> Result<Option<Added>> {
    ed_map::actions::paste(project, copied, map, &PasteOptions::default(), &mut Random::with_seed(1))
}

fn add(project: &Project, map: DocId, objects: Vec<NewEntity>, parent: Option<u32>) -> Result<Option<Added>> {
    ed_map::actions::add(project, map, objects, parent, &IdOptions::default())
}

// ---- As the C# ----

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct UniqueNames {
    copies: bool,
    used: String,
    given: String,
    made: String,
}

#[test]
fn names_are_counted_up() {
    let mut count = 0;
    for UniqueNames { copies, used, given, made } in fixture::<Vec<UniqueNames>>("names") {
        let mut used: UsedNames = used.split('|').map(str::to_owned).collect();
        for (given, made) in given.split('|').zip(made.split('|')) {
            let name = if copies { used.for_copy(given) } else { used.unique(given) };
            assert_eq!(name, made, "{given}");
            assert!(name.is_empty() || used.contains(&name));
            count += 1;
        }
    }
    assert_eq!(count, 1600);
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct MapReferences {
    game: String,
    map: String,
    to: Vec<Found>,
    from: Vec<Found>,
    clashes: String,
    incoming: String,
    unique: Unique,
    prefixed: String,
    renamed: Vec<Renamed>,
    stripped: Vec<Stripped>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Found {
    of: String,
    found: String,
    text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Unique {
    count: usize,
    changed: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Renamed {
    target: usize,
    changed: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Stripped {
    kept: String,
    changed: String,
}

type Entries = Vec<Arc<dyn MapEntry>>;

/// Entries that are in no map.
fn entries(game: ProjectType, text: &str) -> Entries {
    let mut lines: Vec<_> = text.lines().enumerate().collect();
    // As the lists follow each other in a map
    lines.sort_by_key(|(_, line)| ["Part", "Region", "Event"].iter().position(|list| line.starts_with(list)));
    let world = World::new(game, &[&lines.iter().map(|(_, line)| *line).collect::<Vec<_>>().join("\n")]);
    let map = world.map(0);
    let entry = |(id, (index, _)): (&u32, _)| match map.entity(*id).unwrap().data() {
        EntityData::Entry(entry) => (index, entry.copy_entry()),
        other => panic!("{other:?}"),
    };
    let entries: BTreeMap<_, _> = map.objects().iter().zip(lines).map(entry).collect();
    entries.into_values().collect()
}

/// The texts of those that differ, with their indices.
fn changed(before: &str, after: &Entries) -> Vec<String> {
    let text = |entry: &Arc<dyn MapEntry>| entry_text(EntityKind::of(entry.as_ref()).unwrap(), entry.as_ref());
    let before = sorted_lines(before);
    let changed = after.iter().map(text).zip(before).enumerate().filter(|(_, (after, before))| after != before);
    changed.map(|(index, (after, _))| format!("{index}|{after}")).collect()
}

#[test]
fn references_mean_what_they_do_in_the_csharp() {
    let mut count = 0;
    for case in fixture::<Vec<MapReferences>>("references") {
        let game = game(&case.game);
        let world = World::new(game, &[&case.map]);
        let map = world.map(0);
        assert_eq!(world.texts(0), sorted_lines(&case.map));

        let session = world.project.parts.get::<MapSession>().unwrap();
        let check = |expected: &Found, find: fn(&OpenMap, &[u32]) -> Vec<Use>| {
            let of: Vec<_> = numbers(&expected.of).into_iter().map(|index| map.objects()[index]).collect();
            let found = find(map, &of);
            let index = |id| map.index_of(id).unwrap();
            let shown = found.iter().map(|r| format!("{}.{}>{}", index(r.object), r.path, index(r.target)));
            let shown: BTreeSet<_> = shown.collect();
            assert!(
                shown.iter().map(String::as_str).eq(BTreeSet::from_iter(expected.found.lines())),
                "{game:?}: {shown:?}"
            );
            let text = describe_references(session, &found);
            assert_eq!(text.lines().count(), expected.text.lines().count());
            assert_eq!(text.lines().nth(10), expected.text.lines().nth(10));
            if found.len() <= 10 {
                assert_eq!(BTreeSet::from_iter(text.lines()), BTreeSet::from_iter(expected.text.lines()));
            }
            found.len()
        };
        count += case.to.iter().map(|expected| check(expected, references_to)).sum::<usize>();
        count += case.from.iter().map(|expected| check(expected, references_from)).sum::<usize>();

        for clash in case.clashes.lines() {
            let [object, name, others] = clash.split('|').collect::<Vec<_>>()[..] else { panic!("{clash}") };
            let found = name_clashes(map, map.objects()[object.parse::<usize>().unwrap()], name);
            assert_eq!(found, numbers(others).iter().map(|index| map.objects()[*index]).collect::<Vec<_>>());
        }

        let incoming = entries(game, &case.incoming);
        let mut unique = incoming.clone();
        assert_eq!(make_entries_unique(&mut unique, map).unwrap(), case.unique.count);
        assert_eq!(changed(&case.incoming, &unique), sorted_lines(&case.unique.changed), "{game:?}");

        let mut prefixed = incoming.clone();
        prefix_entries(&mut prefixed, "x_").unwrap();
        assert_eq!(changed(&case.incoming, &prefixed), sorted_lines(&case.prefixed));

        for Renamed { target, changed: expected } in &case.renamed {
            let mut renamed = incoming.clone();
            rename_entry(&mut renamed, *target, "a new name").unwrap();
            assert_eq!(changed(&case.incoming, &renamed), sorted_lines(expected));
        }
        for Stripped { kept, changed: expected } in &case.stripped {
            let kept: Entries = numbers(kept).iter().map(|index| incoming[*index].clone()).collect();
            let mut stripped = incoming.clone();
            stripped.iter_mut().for_each(|entry| strip_references(entry, &kept).unwrap());
            assert_eq!(changed(&case.incoming, &stripped), sorted_lines(expected));
        }
        // Copies were changed, not what others have too
        assert!(changed(&case.incoming, &incoming).is_empty());
    }
    assert!(count > 700, "{count} references");
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct GameActions {
    game: String,
    maps: Vec<String>,
    created: String,
    struct_groups: String,
    cases: Vec<Case>,
}

/// What an action did. What is `None` stayed as it was.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Case {
    kind: String,
    /// The objects of the first map that it was done with.
    objects: String,
    text: String,
    order: Option<String>,
    tree: Option<String>,
    changed: String,
    other_order: Option<String>,
    other_tree: Option<String>,
    other_changed: String,
    selected: Option<String>,
    selected_after_undo: Option<String>,

    entry: String,
    direction: String,
    names: Vec<String>,
    follow: bool,
    class: String,
    values: Vec<String>,
    new_values: Vec<String>,
    field: String,
    value: String,
    results: Vec<String>,
    numbers: String,
    models: String,
    made: String,
}

fn order(map: &OpenMap, ids: &[u32]) -> String {
    ids.iter().map(|id| map.name_of(*id).into_owned()).collect::<Vec<_>>().join("|")
}

/// The names of the objects under the root, but for the node with the offset.
fn tree(map: &OpenMap) -> String {
    order(map, &map.entity(map.root()).unwrap().children()[1..])
}

/// The objects of a list as the generator writes them: old ones by their numbers, or `3-7` for several that follow each
/// other, and new ones by their names.
fn numbered(objects: impl IntoIterator<Item = (Option<usize>, String)>) -> String {
    let (mut words, mut run): (Vec<String>, Option<(usize, usize)>) = (Vec::new(), None);
    let shown =
        |(first, last): (usize, usize)| if first == last { format!("{first}") } else { format!("{first}-{last}") };
    for (number, name) in objects {
        match (number, run) {
            (Some(number), Some((first, last))) if number == last + 1 => run = Some((first, number)),
            _ => {
                words.extend(run.take().map(shown));
                run = number.map(|number| (number, number));
            }
        }
        if number.is_none() {
            words.push(name);
        }
    }
    words.extend(run.map(shown));
    words.join("|")
}

/// Names by their places in others, which are both from [`order`].
fn numbers_of(names: &str, old: &str) -> String {
    let old: Vec<_> = old.split('|').collect();
    numbered(names.split('|').map(|name| (old.iter().position(|old| *old == name), name.to_owned())))
}

/// The objects that are selected after a step, by their names. One that leaves the selection gives none.
fn selected(world: &World, changes: &Changes) -> Option<String> {
    let name = |id: &u32| {
        let map = world.project.parts.get::<MapSession>().unwrap().map_of(*id).unwrap();
        format!("{}|{}", map.name(), map.name_of(*id))
    };
    let reveal = changes.reveal.as_ref()?;
    assert_eq!((reveal.editor, reveal.view), (EDITOR, VIEW));
    Some(reveal.objects.iter().map(name).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>().join("\n"))
}

/// The step that the C# action is here, with the copies that it makes.
fn step_of(world: &World, case: &Case, objects: &[u32]) -> Option<(MapStep, Vec<(u32, u32)>)> {
    let project = &world.project;
    let copies = |copies: Option<Copies>| copies.map(|copies| (copies.step, copies.pairs));
    let step = match case.kind.as_str() {
        "Add" => {
            let entry = entries(world.game, &case.entry).remove(0);
            let object = NewEntity { kind: EntityKind::Part, data: EntityData::Entry(entry), children: Vec::new() };
            add(project, world.maps[0], vec![object], None).unwrap().map(|added| added.step)
        }
        "Delete" => delete(project, objects, false).unwrap(),
        "DeleteAndClear" => delete(project, objects, true).unwrap(),
        "Duplicate" => return copies(duplicate(project, objects, &DuplicateOptions::default()).unwrap()),
        "DuplicateAtEnd" => {
            let options = DuplicateOptions { at_end: true, ..DuplicateOptions::default() };
            return copies(duplicate(project, objects, &options).unwrap());
        }
        "DuplicateToMap" => {
            let options = DuplicateOptions { map: Some(world.maps[1]), ..DuplicateOptions::default() };
            return copies(duplicate(project, objects, &options).unwrap());
        }
        "Move" => move_objects(project, objects, &MoveOptions::default()).unwrap(),
        "MoveToMap" => {
            let options = MoveOptions { map: Some(world.maps[1]), ..MoveOptions::default() };
            move_objects(project, objects, &options).unwrap()
        }
        "Reorder" => {
            let direction = match case.direction.as_str() {
                "Up" => Direction::Up,
                "Down" => Direction::Down,
                "Top" => Direction::Top,
                _ => Direction::Bottom,
            };
            reorder(project, objects, direction).unwrap()
        }
        "Rename" => {
            let names = objects.iter().copied().zip(case.names.iter().cloned()).collect();
            rename(project, names, case.follow).unwrap()
        }
        "ChangeClass" => {
            let old = case.class.strip_prefix("Dummy").unwrap();
            change_class(project, objects, &[(old, &case.class)]).unwrap()
        }
        "Set" => set_field(project, objects, &path(&case.field), &Value::I64(case.value.parse().unwrap())).unwrap(),
        "SetItem" => {
            let value = Value::I64(case.value.parse().unwrap());
            set_field(project, objects, &path(&format!("{}[1]", case.field)), &value).unwrap()
        }
        "CopyArray" => {
            let items: Vec<_> = numbers(&case.value).into_iter().map(|item| Value::U32(item as u32)).collect();
            copy_array(project, objects, &path(&case.field), &items).unwrap()
        }
        "SetGroups" => {
            let groups: Vec<_> = numbers(&case.value).into_iter().map(|item| item as u32).collect();
            let new = |object: &u32| NewGroups { object: *object, path: path(&case.field), groups: groups.clone() };
            set_groups(project, objects.iter().map(new).collect()).unwrap()
        }
        other => panic!("{other}"),
    };
    step.map(|step| (step, Vec::new()))
}

/// The objects of a map that are not as before, by their texts.
fn differing(world: &World, index: usize, before: &[String]) -> Vec<String> {
    world.texts(index).into_iter().filter(|text| !before.contains(text)).collect()
}

#[test]
fn actions_do_what_they_do_in_the_csharp() {
    let mut count = 0;
    for GameActions { game: name, maps, cases, .. } in fixture::<Vec<GameActions>>("actions") {
        let maps: Vec<_> = maps.iter().map(String::as_str).collect();
        for case in cases.iter().filter(|case| case.kind != "Reserve") {
            let mut world = World::new(game(&name), &maps);
            let context = format!("{name}: {} {}", case.kind, case.objects);
            let objects: Vec<_> = numbers(&case.objects).iter().map(|index| world.map(0).objects()[*index]).collect();
            for (object, values) in objects.iter().zip(&case.values) {
                for (field, value) in values.lines().map(|line| line.split_once('=').unwrap()) {
                    world.set(*object, field, value);
                }
            }
            let before = [world.texts(0), world.texts(1)];
            let place = |world: &World, index: usize| {
                let map = world.map(index);
                (order(map, map.objects()), tree(map))
            };
            let start = [place(&world, 0), place(&world, 1)];

            let Some((step, pairs)) = step_of(&world, case, &objects) else {
                assert_eq!((&case.order, &case.tree, case.changed.as_str()), (&None, &None, ""), "{context}");
                continue;
            };
            assert_eq!(step.describe().name, case.text, "{context}");
            let Reports { applied, undone, .. } = world.run(step);

            let expected =
                [(&case.order, &case.tree, &case.changed), (&case.other_order, &case.other_tree, &case.other_changed)];
            for (index, (order, tree, changed)) in expected.into_iter().enumerate() {
                let (old, old_tree) = &start[index];
                let (found, found_tree) = place(&world, index);
                match order {
                    None => assert_eq!(found, *old, "{context}"),
                    Some(order) => assert_eq!(numbers_of(&found, old), *order, "{context}"),
                }
                match tree.as_deref() {
                    None => assert_eq!(found_tree, *old_tree, "{context}"),
                    Some("as Order") => assert_eq!(found_tree, found, "{context}"),
                    Some(tree) => assert_eq!(numbers_of(&found_tree, old), tree, "{context}"),
                }
                let mut found = differing(&world, index, &before[index]);
                // The C# leaves the references between copies on their originals
                for (original, copy) in &pairs {
                    let session = world.project.parts.get::<MapSession>().unwrap();
                    let name = |id: u32| session.map_of(id).unwrap().name_of(id).into_owned();
                    let (original, copy) = (format!("={}", name(*original)), format!("={}", name(*copy)));
                    found.iter_mut().for_each(|text| *text = text.replace(&copy, &original));
                }
                assert_eq!(found, sorted_lines(changed), "{context}");
            }
            let selected_before = selected(&world, &applied);
            assert_eq!(selected_before, case.selected, "{context}");
            for ((object, old), new) in objects.iter().zip(&case.values).zip(&case.new_values) {
                // The new ones are only those that differ. A field that the new class doesn't have is empty there
                let values: BTreeMap<_, _> = old.lines().chain(new.lines()).filter_map(|l| l.split_once('=')).collect();
                for (field, value) in values {
                    let found = world.session().map_of(*object).unwrap().value(*object, field).ok();
                    assert_eq!(found.and_then(|found| found.as_integer()), value.parse().ok(), "{context} {field}");
                }
            }
            for (object, expected) in objects.iter().zip(&case.results) {
                let shown = |value: &Value| value.as_integer().unwrap().to_string();
                let value = match world.value(*object, &case.field) {
                    Value::Array(items) => items.iter().map(shown).collect::<Vec<_>>().join(" "),
                    value => shown(&value),
                };
                assert_eq!(value, *expected, "{context}");
            }
            world.undo();
            // An undo that says nothing leaves the selection that the action made
            let expected = case.selected_after_undo.clone();
            assert_eq!(selected(&world, &undone).or(selected_before), expected, "{context}");
            count += 1;
        }
    }
    assert!(count > 350, "{count} actions");
}

#[test]
fn created_objects_are_named_as_in_the_csharp() {
    let mut count = 0;
    for GameActions { game: name, maps, created, .. } in fixture::<Vec<GameActions>>("actions") {
        let mut world = World::new(game(&name), &[&maps[0]]);
        let map = world.maps[0];
        let mut found = [EntityKind::Part, EntityKind::Region, EntityKind::Event].map(|kind| (kind, Vec::new()));
        for line in created.lines() {
            let [list, class, model, expected] = line.split('|').collect::<Vec<_>>()[..] else { panic!("{line}") };
            let (kind, classes) = found.iter_mut().find(|(kind, _)| format!("{kind:?}") == list).unwrap();
            if classes.last() != Some(&class) {
                classes.push(class);
            }
            let object = new_object(world.map(0), *kind, class).unwrap();
            let model = (!model.is_empty()).then(|| (path("ModelName"), model.into()));
            let added = create(&world.project, map, object, model.into_iter().collect(), None, None).unwrap().unwrap();
            let id = added.objects[0];
            assert_eq!(added.step.describe().name, format!("Add {expected}"));
            added.step.run(&mut world.project).unwrap();
            assert_eq!(world.map(0).name_of(id), expected, "{name}: {line}");
            assert_eq!(world.map(0).objects().last(), Some(&id));
            count += 1;
        }
        for (kind, expected) in found {
            let mut classes = classes(world.map(0), kind);
            // The C# can't save these
            classes.retain(|class| expected.contains(class) || !matches!(name.as_str(), "NR" | "DB_NT"));
            assert_eq!(BTreeSet::from_iter(classes), BTreeSet::from_iter(expected), "{name}");
        }
    }
    assert!(count > 800, "{count} objects");
}

#[test]
fn parts_get_the_names_and_numbers_of_the_csharp() {
    for GameActions { game: name, maps, cases, .. } in fixture::<Vec<GameActions>>("actions") {
        let case = cases.iter().find(|case| case.kind == "Reserve").unwrap();
        let mut world = World::new(game(&name), &[&maps[0]]);
        let objects = world.map(0).objects().to_vec();
        for (part, model) in objects.iter().zip(case.models.lines()) {
            world.set(*part, "ModelName", model);
        }
        for line in case.numbers.lines() {
            let [part, field, number] = line.split('|').collect::<Vec<_>>()[..] else { panic!("{line}") };
            world.set(objects[part.parse::<usize>().unwrap()], field, number);
        }
        let first = HashSet::from([objects[0]]);
        let mut free = PartNumbers::of(world.map(0), &first);
        let mut names = UsedNames::of_kind(world.map(0), EntityKind::Part, &first);
        let made = lines(case.order.as_deref().unwrap()).into_iter().map(|model| {
            let PartNumber { name, field } = free.reserve(model, &mut names);
            let number = |of: &str| field.filter(|(field, _)| *field == of).map(|(_, number)| number.to_string());
            [name, number("InstanceID").unwrap_or_default(), number("TypeIndex").unwrap_or_default()].join("|")
        });
        assert_eq!(made.collect::<Vec<_>>(), lines(&case.made), "{name}");
    }
}

#[test]
fn a_group_is_the_condition_of_the_others() {
    let mut count = 0;
    for GameActions { game: name, struct_groups, .. } in fixture::<Vec<GameActions>>("actions") {
        for line in struct_groups.lines() {
            let mut world = World::new(game(&name), &["Part|ConnectCollision|h000100"]);
            let part = world.id("h000100");
            let groups = |text: &str| numbers(text).into_iter().map(|group| group as u32).collect::<Vec<_>>();
            let [condition, before, new, condition_after, after] = line.split('|').collect::<Vec<_>>()[..] else {
                panic!("{line}")
            };
            world.set(part, "DisplayGroupStruct.Condition", condition);
            for (index, group) in groups(before).into_iter().enumerate() {
                let field = format!("DisplayGroupStruct.DispGroups[{index}]");
                let is_signed = matches!(world.value(part, &field), Value::I32(_));
                let group = if is_signed { i64::from(group as i32) } else { i64::from(group) };
                world.set(part, &field, &group.to_string());
            }
            let new = NewGroups { object: part, path: path("DisplayGroupStruct"), groups: groups(new) };
            if let Some(step) = set_groups(&world.project, vec![new]).unwrap() {
                world.run(step);
            }
            let found = world.value(part, "DisplayGroupStruct.DispGroups");
            let bits = |value: &Value| value.as_integer().unwrap() as u32;
            let found: Vec<_> = (0..8).filter_map(|index| Some(bits(&found.item(index)?))).collect();
            assert_eq!(found, groups(after), "{name}: {line}");
            let condition = world.value(part, "DisplayGroupStruct.Condition").as_integer();
            assert_eq!(condition, condition_after.parse().ok(), "{name}: {line}");
            count += 1;
        }
    }
    assert!(count >= 24, "{count}");
}

// ---- Beyond the C# ----

/// Three routes with one name, which a reference tells apart by a number, and an event of another class with it.
const ROUTES: &str = "\
Part|Enemy|first|WalkRouteName=route
Part|Enemy|second|WalkRouteName=route {2}
Part|Enemy|third|WalkRouteName=route {3}
Region|Other|spot
Event|PatrolInfo|route|WalkRegionNames[0]=spot
Event|PatrolInfo|route
Event|PatrolInfo|route
Event|Other|route";

/// The routes of the first three enemies.
fn routes(world: &World) -> [String; 3] {
    ["first", "second", "third"].map(|name| match world.value(world.id(name), "WalkRouteName") {
        Value::String(name) => name,
        _ => String::new(),
    })
}

/// A world with the routes, their ids, and an empty map.
fn world_with_routes() -> (World, [u32; 3]) {
    let world = World::new(ProjectType::SDT, &[ROUTES, "Event|PatrolInfo|other"]);
    let found = world.map(0).objects()[4..7].try_into().unwrap();
    (world, found)
}

#[test]
fn a_reference_with_a_number_follows_its_event() {
    type MakeStep = dyn Fn(&World, [u32; 3]) -> Result<Option<MapStep>>;
    let expect = |change: &MakeStep, expected: [&str; 3]| {
        let (mut world, objects) = world_with_routes();
        let step = change(&world, objects).unwrap().unwrap();
        world.run(step);
        assert_eq!(routes(&world), expected);
        world
    };

    expect(
        &|world, [_, second, _]| rename(&world.project, vec![(second, "path".into())], true),
        ["route", "path", "route {2}"],
    );
    expect(
        &|world, [_, second, third]| rename_all(&world.project, &[second, third], "path", true),
        ["route", "path-PatrolInfo_0", "path-PatrolInfo_1"],
    );
    // Both can't have the name
    let both = |world: &World, [_, second, third]: [u32; 3]| {
        rename(&world.project, vec![(second, "path".into()), (third, "path".into())], true)
    };
    expect(&both, ["route", "path", "path_0001"]);
    // The first stays without a target, and the others keep theirs
    expect(
        &|world, [first, ..]| rename(&world.project, vec![(first, "path".into())], false),
        ["route", "route", "route {2}"],
    );
    expect(
        &|world, [first, ..]| set_field(&world.project, &[first], &path("Name"), &"path".into()),
        ["route", "route", "route {2}"],
    );
    expect(
        &|world, [_, _, third]| reorder(&world.project, &[third], Direction::Top),
        ["route {2}", "route {3}", "route"],
    );
    expect(&|world, [first, ..]| delete(&world.project, &[first], false), ["route", "route", "route {2}"]);
    expect(&|world, [first, ..]| delete(&world.project, &[first], true), ["", "route", "route {2}"]);
    expect(
        &|world, [first, ..]| change_class(&world.project, &[first], &[("PatrolInfo", "Other")]),
        ["route", "route", "route {2}"],
    );
}

#[test]
fn copies_use_the_copies_of_what_their_originals_use() {
    let (mut world, [_, route, _]) = world_with_routes();
    let [enemy, first] = world.ids(["second", "first"]);
    let Copies { step, pairs } =
        duplicate(&world.project, &[enemy, route, first], &DuplicateOptions::default()).unwrap().unwrap();
    assert_eq!(pairs.iter().map(|(original, _)| *original).collect::<Vec<_>>(), [enemy, route, first]);
    let reports = world.run(step);
    let [enemy_copy, route_copy, first_copy] = [0, 1, 2].map(|index: usize| pairs[index].1);
    assert_eq!(world.map(0).name_of(route_copy), "route_0001");
    assert_eq!(world.value(enemy_copy, "WalkRouteName"), "route_0001".into());
    // This one wasn't duplicated with its route
    assert_eq!(world.value(first_copy, "WalkRouteName"), "route".into());
    assert_eq!(routes(&world), ["route", "route {2}", "route {3}"]);
    assert_eq!(reports.applied.ids, ChangedIds::These(vec![enemy_copy, route_copy, first_copy]));

    let options = DuplicateOptions { map: Some(world.maps[1]), ..DuplicateOptions::default() };
    let Copies { step, pairs } = duplicate(&world.project, &[route, enemy], &options).unwrap().unwrap();
    let reports = world.run(step);
    assert_eq!(
        world.texts(1),
        ["Event|PatrolInfo|other", "Event|PatrolInfo|route_0001", "Part|Enemy|second_0001|WalkRouteName=route_0001"]
    );
    assert_eq!(world.value(pairs[1].1, "WalkRouteName"), "route_0001".into());
    assert_eq!(reports.applied.docs, [world.maps[1]]);
}

#[test]
fn references_go_to_another_map_with_their_targets() {
    let (mut world, [_, route, _]) = world_with_routes();
    let enemy = world.id("second");
    let target = MoveOptions { map: Some(world.maps[1]), ..MoveOptions::default() };
    let step = move_objects(&world.project, &[enemy, route], &target).unwrap().unwrap();
    let reports = world.run(step);
    assert_eq!(reports.applied.docs, world.maps);
    assert_eq!(
        world.texts(1),
        ["Event|PatrolInfo|other", "Part|Enemy|second|WalkRouteName=route", "Event|PatrolInfo|route"]
    );
    assert_eq!(routes(&world), ["route", "route", "route {2}"]);

    // Another one can't follow it, whatever its class is
    let before = state(&world.project);
    for (object, class) in
        [(world.map(0).objects()[3], "PatrolInfo"), (*world.map(0).objects().last().unwrap(), "Other")]
    {
        assert_eq!(world.map(0).entity(object).unwrap().entry().unwrap().kind().name, class);
        let error = move_objects(&world.project, &[object], &target).err().unwrap();
        assert_eq!(error.code, ErrorCode::Refused);
        assert!(error.message.contains("route") && error.message.contains("m11_00_00_00"), "{error}");
    }
    assert!(state(&world.project) == before);
}

#[test]
fn a_reference_can_differ_by_case() {
    let mut world = World::new(
        ProjectType::DS3,
        &["Part|Collision|h000100\nPart|Collision|h000200\nPart|Enemy|enemy|CollisionName=H000100"],
    );
    let [collision, other, enemy] = world.ids(["h000100", "h000200", "enemy"]);
    let found = references_to(world.map(0), &[collision]);
    let expected = Use { object: enemy, path: path("CollisionName"), name: "H000100".into(), target: collision };
    assert_eq!(found, [expected]);

    // Now another one has exactly the name in the reference
    let step = rename(&world.project, vec![(other, "H000100".into())], true).unwrap().unwrap();
    world.run(step);
    assert_eq!(world.value(enemy, "CollisionName"), "h000100".into());
}

#[test]
fn an_object_that_names_itself_is_renamed_with_that() {
    let text = "Part|Asset|AEG001_001_9000|PartNames[0]=AEG001_001_9000|PartNames[4]=AEG001_001_9000";
    let mut world = World::new(ProjectType::ER, &[text]);
    let asset = world.id("AEG001_001_9000");
    let map = world.map(0);
    assert!(references_to(map, &[asset]).is_empty() && references_from(map, &[asset]).is_empty());
    let step = rename_all(&world.project, &[asset], "door", true).unwrap().unwrap();
    world.run(step);
    assert_eq!(world.texts(0), ["Part|Asset|door|PartNames[0]=door|PartNames[4]=door"]);
}

#[test]
fn the_parts_of_a_composite_shape_follow_their_regions() {
    let mut world = World::new(ProjectType::ER, &["Region|Other|whole\nRegion|Other|half"]);
    let [whole, half] = world.ids(["whole", "half"]);
    let ty = world.map(0).fields(whole).unwrap().object_type();
    let FieldType::AnyOf(_, shapes) = ty.field("Shape").unwrap().ty.required().clone() else { panic!() };
    let composite = shapes.iter().find(|shape| shape.name.ends_with("Composite")).unwrap();
    let shape = Value::Object(Box::new(ObjectValue::new(composite.clone())));
    let shape = NewValue { object: whole, path: path("Shape"), value: shape };
    let child = NewValue { object: whole, path: path("Shape.Children[1].RegionName"), value: "half".into() };
    let step = set_fields(&world.project, vec![shape, child]).unwrap().unwrap();
    assert_eq!(step.describe().name, "Set Shape, RegionName on whole");
    world.run(step);

    let found = references_to(world.map(0), &[half]);
    assert_eq!(found.iter().map(|found| found.path.to_string()).collect::<Vec<_>>(), ["Shape.Children[1].RegionName"]);
    let step = rename_all(&world.project, &[half], "part", true).unwrap().unwrap();
    world.run(step);
    assert_eq!(world.value(whole, "Shape.Children[1].RegionName"), "part".into());
}

#[test]
fn part_poses_belong_to_their_parts() {
    let poses = [
        (ProjectType::DS2S, EntityData::entry(sb_msb::ds2::part_poses::PartPose::new_of(0))),
        (ProjectType::DS3, EntityData::entry(sb_msb::ds3::parts_poses::PartsPose::new_of(0))),
    ];
    for (game, data) in poses {
        let mut world = World::new(game, &["Part|MapPiece|piece\nPart|MapPiece|other"]);
        let [part, other] = world.ids(["piece", "other"]);
        let new = NewEntity { kind: EntityKind::PartPose, data, children: Vec::new() };
        let Added { step, objects } = add(&world.project, world.maps[0], vec![new], None).unwrap().unwrap();
        let pose = objects[0];
        world.run(step);
        assert_eq!(world.map(0).entity(pose).unwrap().parent(), Some(world.map(0).root()));
        let step = set_field(&world.project, &[pose, part], &path("PartName"), &"piece".into()).unwrap().unwrap();
        assert_eq!(step.describe().name, "Set PartName on (unnamed)");
        world.run(step);

        let step = rename_all(&world.project, &[part], "renamed", true).unwrap().unwrap();
        world.run(step);
        assert_eq!(world.value(pose, "PartName"), "renamed".into(), "{game:?}");
        assert_eq!(references_from(world.map(0), &[pose])[0].target, part);

        let step = delete(&world.project, &[part, other], true).unwrap().unwrap();
        world.run(step);
        assert_eq!((world.map(0).objects(), world.value(pose, "PartName")), (&[pose][..], Value::Null));
    }
}

/// Adds a file with lights or nav meshes to a map. The nodes stand for what is in it.
fn add_file(world: &mut World, map: usize, kind: FileKind, of: EntityKind, names: &[&str]) -> (DocId, u32) {
    let child = |name: &&str| NewEntity {
        kind: of,
        data: EntityData::object(Node { name: (*name).into(), ..Node::default() }),
        children: Vec::new(),
    };
    let node = NewNode {
        at_root: false,
        data: EntityData::File(format!("file_{}", world.map(map).files().len())),
        kind: EntityKind::Editor,
        children: names.iter().map(child).collect(),
    };
    let count = world.map(map).files().len();
    let path = VfsPath::new(&format!("/map/{map}/{count}.bin")).unwrap();
    let map = world.maps[map];
    let doc = MapSession::open_file(&mut world.project, map, NewFile { kind, path, node: Some(node) }).unwrap();
    (doc, world.map_of(map).files()[count].node.unwrap())
}

#[test]
fn lights_stay_in_their_files() {
    let mut world = World::new(ProjectType::ER, &["Part|MapPiece|piece", "Part|MapPiece|other"]);
    let (first, node) = add_file(&mut world, 0, FileKind::BTL, EntityKind::Light, &["light_01", "light_02"]);
    let (second, target) = add_file(&mut world, 1, FileKind::BTL, EntityKind::Light, &["light_01"]);
    let light = world.map(0).entity(node).unwrap().children()[0];

    let Copies { step, pairs } = duplicate(&world.project, &[light], &DuplicateOptions::default()).unwrap().unwrap();
    let reports = world.run(step);
    let copy = pairs[0].1;
    assert_eq!(world.map(0).name_of(copy), "light_03");
    assert_eq!(world.map(0).entity(node).unwrap().children()[..2], [light, copy]);
    assert_eq!((&reports.applied.docs[..], &reports.undone.docs[..]), (&[first][..], &[first][..]));

    // Its file has to be known in another map, where names of lights can be the same
    let without = MoveOptions { map: Some(world.maps[1]), ..MoveOptions::default() };
    let error = move_objects(&world.project, &[light], &without).err().unwrap();
    assert_eq!(error.code, ErrorCode::Refused);
    let wrong = MoveOptions { node: Some(node), ..without.clone() };
    assert!(move_objects(&world.project, &[light], &wrong).is_err());
    let options = MoveOptions { node: Some(target), ..without };
    let step = move_objects(&world.project, &[light], &options).unwrap().unwrap();
    let reports = world.run(step);
    assert_eq!(world.map(1).entity(target).unwrap().children()[1], light);
    assert_eq!(reports.applied.docs, [first, second]);

    let options = DuplicateOptions { map: Some(world.maps[1]), node: Some(target), ..DuplicateOptions::default() };
    let Copies { step, pairs } = duplicate(&world.project, &[copy], &options).unwrap().unwrap();
    world.run(step);
    assert_eq!(world.map(1).entity(target).unwrap().children()[2], pairs[0].1);
    let [last] = world.ids(["light_02"]);
    let step = delete(&world.project, &[last, node], false).unwrap().unwrap();
    assert_eq!(step.describe().name, "Delete light_02");
    assert_eq!(world.run(step).applied.docs, [first]);
}

#[test]
fn what_is_under_an_object_goes_with_it() {
    let mut world = World::new(ProjectType::ER, &["Part|MapPiece|piece", "Part|MapPiece|other"]);
    let part = world.id("piece");
    let below = |name: &str| NewEntity {
        kind: EntityKind::MapLimitEdge,
        data: EntityData::object(Node { name: name.into(), ..Node::default() }),
        children: Vec::new(),
    };
    let area = NewEntity { kind: EntityKind::MapLimitArea, children: vec![below("a"), below("b")], ..below("area") };
    let Added { step, objects } = add(&world.project, world.maps[0], vec![area], Some(part)).unwrap().unwrap();
    let area = objects[0];
    world.run(step);
    assert_eq!(order(world.map(0), world.map(0).objects()), "piece|area|a|b");
    let edge = world.id("b");

    // Their copies would need others, and another map a file for them
    let error = duplicate(&world.project, &[area], &DuplicateOptions::default()).err().unwrap();
    assert_eq!(error.code, ErrorCode::Unsupported);
    let options = MoveOptions { map: Some(world.maps[1]), ..MoveOptions::default() };
    let error = move_objects(&world.project, &[area], &options).err().unwrap();
    assert_eq!(error.code, ErrorCode::Refused);

    let step = move_objects(&world.project, &[part], &options).unwrap().unwrap();
    world.run(step);
    assert_eq!(order(world.map(1), world.map(1).objects()), "other|piece|area|a|b");
    assert_eq!(world.map(1).entity(edge).unwrap().parent(), Some(area));
    let step = delete(&world.project, &[edge, part], false).unwrap().unwrap();
    let reports = world.run(step);
    assert_eq!(order(world.map(1), world.map(1).objects()), "other");
    let ChangedIds::These(ids) = reports.applied.ids else { panic!() };
    assert_eq!(ids.len(), 4);
}

// ---- Fields ----

const PARTS: &str = "Part|Enemy|a\nPart|Enemy|b\nPart|MapPiece|piece\nRegion|Other|region";

#[test]
fn values_get_the_type_of_their_field() {
    for game in [ProjectType::DS2S, ProjectType::DS3, ProjectType::ER, ProjectType::AC6] {
        let mut world = World::new(game, &["Part|MapPiece|piece\nPart|MapPiece|other"]);
        let [piece, other] = world.ids(["piece", "other"]);
        let new = |object, field: &str, value: Value| NewValue { object, path: path(field), value };
        let step = set_fields(
            &world.project,
            vec![
                new(piece, "Position.Y", Value::I64(3)),
                new(other, "ModelName", "m000001".into()),
                // Has it already
                new(other, "Position.X", Value::F64(0.0)),
            ],
        );
        let step = step.unwrap().unwrap();
        assert_eq!(step.describe().name, "Set Position, ModelName on 2 objects");
        world.run(step);
        assert_eq!(world.value(piece, "Position.Y"), Value::F32(3.0));

        // Nothing is set when one of them doesn't fit
        let before = state(&world.project);
        for wrong in [new(other, "Position", "text".into()), new(other, "Nothing", Value::Null)] {
            let result = set_fields(&world.project, vec![new(piece, "Position.Y", Value::I64(4)), wrong]);
            assert_eq!(result.err().unwrap().code, ErrorCode::Invalid);
        }
        assert!(set_fields(&world.project, vec![new(piece, "Position.Y", Value::I64(3))]).unwrap().is_none());
        assert!(set_fields(&world.project, Vec::new()).unwrap().is_none());
        assert!(state(&world.project) == before);
    }
}

#[test]
fn the_history_counts_many_fields() {
    let mut world = World::new(ProjectType::ER, &[PARTS]);
    let [a, b] = world.ids(["a", "b"]);
    let name = |objects: &[u32], fields: &[&str]| {
        let new = |object: &u32| {
            let object = *object;
            fields.iter().map(move |field| NewValue { object, path: path(field), value: Value::I64(7) })
        };
        let step = set_fields(&world.project, objects.iter().flat_map(new).collect()).unwrap().unwrap();
        step.describe().name
    };
    let fields = ["NPCParamID", "ThinkParamID", "TalkID", "CharaInitID"];
    assert_eq!(name(&[a, b], &fields[..3]), "Set NPCParamID, ThinkParamID, TalkID on 2 objects");
    assert_eq!(name(&[a, b], &fields), "Set 4 fields on 2 objects");
    assert_eq!(name(&[a], &fields), "Set NPCParamID, ThinkParamID, TalkID, CharaInitID on a");
    assert_eq!(name(&[a, b], &["Position.X", "Rotation.Y"]), "Transform 2 objects");
    assert_eq!(name(&[a], &["Position.X", "Position.Y"]), "Set Position on a");
    assert_eq!(name(&[a], &["EntityGroupIDs[0]", "EntityGroupIDs[3]"]), "Set EntityGroupIDs on a");
    world.set(a, "Name", "");
    let step = set_field(&world.project, &[a], &path("TalkID"), &Value::I64(1)).unwrap().unwrap();
    assert_eq!(step.describe().name, "Set TalkID on (unnamed)");
}

#[test]
fn an_edit_of_a_property_reaches_all_objects_that_have_it() {
    let mut world = World::new(ProjectType::ER, &[PARTS]);
    let [a, b, piece, region] = world.ids(["a", "b", "piece", "region"]);
    let set = |path: &str, text: &str| PropertyEdit::Set { path: path.into(), text: vec![Some(text.into())] };
    let all = [a, b, piece, region, a];
    let step = edit_property(&world.project, &all, &set("NPCParamID", "12")).unwrap().unwrap();
    assert_eq!(step.describe().name, "Set NPCParamID on 2 objects");
    world.run(step);
    assert_eq!((world.value(a, "NPCParamID"), world.value(b, "NPCParamID")), (Value::I32(12), Value::I32(12)));
    // Only one of them changes, but the C# names all
    world.set(a, "NPCParamID", "13");
    let step = edit_property(&world.project, &all, &set("NPCParamID", "12")).unwrap().unwrap();
    assert_eq!(step.describe().name, "Set NPCParamID on 2 objects");
    assert_eq!(world.run(step).applied.ids, ChangedIds::These(vec![a]));
    assert!(edit_property(&world.project, &all, &set("NPCParamID", "12")).unwrap().is_none());

    // Dragged by two steps
    let edit = PropertyEdit::Step { path: "Rotation".into(), part: 1, steps: 2.0 };
    let step = edit_property(&world.project, &[a, b], &edit).unwrap().unwrap();
    world.run(step);
    assert!(world.value(a, "Rotation.Y") != Value::F32(0.0) && world.value(a, "Rotation.X") == Value::F32(0.0));

    // The parts that aren't typed stay
    world.set(a, "Position.Y", "5");
    let edit = PropertyEdit::Set { path: "Position".into(), text: vec![Some("1.5".into()), None, None] };
    let step = edit_property(&world.project, &[a, region], &edit).unwrap().unwrap();
    world.run(step);
    assert_eq!(world.value(a, "Position"), Value::Vector3(sb_io::Vector3::new(1.5, 5.0, 0.0)));
    assert_eq!(world.value(region, "Position"), Value::Vector3(sb_io::Vector3::new(1.5, 0.0, 0.0)));

    let before = state(&world.project);
    for (edit, code) in [
        (set("NPCParamID", "many"), ErrorCode::Invalid),
        (set("Nothing", "1"), ErrorCode::NotFound),
        (set("[", "1"), ErrorCode::Invalid),
        (PropertyEdit::Remove { path: "EntityGroupIDs".into(), index: 1 }, ErrorCode::Refused),
        (PropertyEdit::insert("Name", 0), ErrorCode::Refused),
    ] {
        let error = edit_property(&world.project, &all, &edit).err().unwrap_or_else(|| panic!("{edit:?}"));
        assert_eq!(error.code, code, "{edit:?}: {error}");
    }
    assert!(state(&world.project) == before);
}

#[test]
fn items_come_and_go() {
    let mut world = World::new(ProjectType::ER, &[PARTS]);
    let [a, region] = world.ids(["a", "region"]);
    let step = add_item(&world.project, &[a], &path("EntityGroupIDs"), 0, None).unwrap().unwrap();
    assert!(step.run(&mut world.project).is_err());
    let list = path("UnkA");
    let step = add_item(&world.project, &[region], &list, 99, None).unwrap().unwrap();
    assert!(step.describe().name.starts_with("Add "), "{:?}", step.describe());
    world.run(step);
    let count = world.value(region, &list.to_string()).len().unwrap();
    let step = remove_item(&world.project, &[region], &list, count - 1).unwrap().unwrap();
    world.run(step);
    assert_eq!(world.value(region, &list.to_string()).len(), Some(count - 1));
    let step = remove_item(&world.project, &[region], &list, count + 5).unwrap().unwrap();
    let before = state(&world.project);
    assert!(step.run(&mut world.project).is_err());
    assert!(state(&world.project) == before);
}

/// A file with several things that are shown as objects each, as a file of nav meshes.
#[derive(Debug, Clone, Default, PartialEq)]
struct Whole {
    parts: [Node; 2],
}

sb_fields::fields! {
    Whole as "Test.Whole" {
        parts "Parts" (private_set),
    }
}

#[test]
fn what_is_inside_another_object_changes_there() {
    let mut world = World::new(ProjectType::ER, &["Part|MapPiece|piece"]);
    let mut whole = Whole::default();
    whole.parts[1].name = "second".into();
    let [of, first, second] = [(); 3].map(|()| world.project.new_id());
    let root = world.map(0).root();
    let placed = |id, parent, child_index, data| {
        let index = (id - of) as usize + 1;
        Placed { id, index, parent, child_index, kind: EntityKind::Navmesh, data }
    };
    let inside = |index| EntityData::Inside { of, path: path(&format!("Parts[{index}]")) };
    let child_index = world.map(0).entity(root).unwrap().children().len();
    let objects = vec![
        placed(of, root, child_index, EntityData::object(whole)),
        placed(first, of, 0, inside(0)),
        placed(second, of, 1, inside(1)),
    ];
    let map = world.maps[0];
    world.session().edit(map).unwrap().insert(objects).unwrap();

    let values = [(first, 1), (second, 2), (of, 3)].map(|(object, x)| NewValue {
        object,
        path: path(if object == of { "Parts[1].Position.Z" } else { "Position.X" }),
        value: Value::I64(x),
    });
    let step = set_fields(&world.project, values.to_vec()).unwrap().unwrap();
    assert_eq!(world.run(step).applied.ids, ChangedIds::These(vec![first, second, of]));
    // A list that belongs to its object is only changed item by item
    let parts = world.value(of, "Parts");
    let error = set_field(&world.project, &[of], &path("Parts"), &parts).err().unwrap();
    assert_eq!(error.code, ErrorCode::Refused);
    let position = |x, y, z| Value::Vector3(sb_io::Vector3 { x, y, z });
    assert_eq!(world.value(of, "Parts[0].Position"), position(1.0, 0.0, 0.0));
    assert_eq!(world.value(second, "Position"), position(2.0, 0.0, 3.0));

    // One alone can't go or be copied, but it goes with the whole
    for result in [
        delete(&world.project, &[second], false),
        move_objects(&world.project, &[second], &MoveOptions::default()),
        duplicate(&world.project, &[second], &DuplicateOptions::default())
            .map(|copies| copies.map(|copies| copies.step)),
    ] {
        assert_eq!(result.err().unwrap().code, ErrorCode::Unsupported);
    }
    let step = delete(&world.project, &[second, of], false).unwrap().unwrap();
    world.run(step);
    assert_eq!(world.texts(0), ["Part|MapPiece|piece"]);
}

// ---- Names ----

#[test]
fn a_taken_name_is_refused() {
    let mut world = World::new(ProjectType::ER, &[&format!("{PARTS}\nEvent|Other|\nEvent|Other|"), "Part|Enemy|c"]);
    let [a, b, region, c] = world.ids(["a", "b", "region", "c"]);
    let rename_one = |world: &World, object, name: &str| rename_all(&world.project, &[object], name, true);
    let error = rename_one(&world, a, "b").err().unwrap();
    assert_eq!(
        (error.code, error.message.contains("\"b\"") && error.message.contains("m10_00_00_00")),
        (ErrorCode::Refused, true)
    );
    assert_eq!(name_clashes(world.map(0), a, "b"), [b]);
    // The same name in another list, in another map, or in another case is another one
    for (object, name) in [(region, "b"), (c, "a"), (b, "A")] {
        let step = rename_one(&world, object, name).unwrap().unwrap();
        world.run(step);
        assert_eq!(world.map(0).name_of(a), "a");
    }
    // Any number of objects can be without a name
    let step = rename_one(&world, a, "").unwrap().unwrap();
    assert_eq!(step.describe().name, "Rename a to ");
    world.run(step);
    let empty = world.map(0).objects()[4];
    assert!(rename_one(&world, empty, "").unwrap().is_none());
    assert!(name_clashes(world.map(0), empty, "").is_empty());
}

#[test]
fn parts_are_named_after_their_models_once() {
    let numbers = |game| match game {
        ProjectType::ER | ProjectType::NR => ["9000", "9001"],
        _ => ["0000", "0001"],
    };
    for game in ProjectType::GAMES {
        if sb_maps::read::MapFile::new(game).is_err() {
            continue;
        }
        let class = "MapPiece";
        let text = format!("Part|{class}|x\nPart|{class}|y\nPart|{class}|z\nPart|{class}|none");
        let mut world = World::new(game, &[&text]);
        let [x, y, z, none] = world.ids(["x", "y", "z", "none"]);
        let [first, second] = numbers(game).map(|number| format!("m1000_{number}"));
        for part in [x, y, z] {
            world.set(part, "ModelName", "m1000");
        }
        // Has its name already
        world.set(y, "Name", &first);
        if world.map(0).value(y, "InstanceID").is_ok() {
            world.set(y, "InstanceID", numbers(game)[0]);
        }
        let step = rename_after_models(&world.project, &[x, y, none], true).unwrap().unwrap();
        world.run(step);
        assert_eq!([x, y, z, none].map(|id| world.map(0).name_of(id)), [&*second, &*first, "z", "none"], "{game:?}");
        assert!(rename_after_models(&world.project, &[x, y, none], true).unwrap().is_none(), "{game:?}");
        if game == ProjectType::ER {
            assert_eq!(world.value(x, "InstanceID"), Value::I32(9001));
        }
        if game == ProjectType::AC6 {
            // The first that no other part has, which all have 0
            assert_eq!(world.value(x, "TypeIndex").as_integer(), Some(1));
        }
    }
}

struct TempFolder(PathBuf);

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn selection_tool_changes_use_map_history_and_save() {
    let mut world = World::new(ProjectType::ER, &[PARTS]);
    let map = world.map(0).name().to_owned();
    world.project.parts.insert(MapData::default());
    let group = MapGroupEntry { guid: "1".into(), objects: vec!["a".into()], ..MapGroupEntry::default() };
    let invalid = change_groups(&mut world.project, |groups| {
        groups.add(&map, group.clone());
        groups.add("closed", group.clone());
    });
    assert!(invalid.is_err());
    assert_eq!(ChangedLists::unsaved(&world.project, &map), None);
    change_groups(&mut world.project, |groups| groups.add(&map, group.clone())).unwrap();
    change_groups(&mut world.project, |_| {}).unwrap();
    let pending = ChangedLists::unsaved(&world.project, &map).unwrap().groups.unwrap();
    assert_eq!(pending.of(&map), &[group]);
    world.undo();
    assert!(world.project.parts.get::<MapData>().unwrap().groups.of(&map).is_empty());
}

#[test]
fn the_lists_of_the_project_follow_a_name() {
    let shared = new_shared();
    let mut world = World::with(shared.clone(), ProjectType::ER, &[PARTS]);
    let [a, b, piece] = world.ids(["a", "b", "piece"]);
    let map = world.map(0).name().to_owned();
    let mut data = MapData::default();
    data.object_names.set(&map, "a", "Guard");
    data.object_names.set(&map, "b", "Dog");
    let group = |guid: &str, objects: &[&str]| MapGroupEntry {
        guid: guid.into(),
        objects: objects.iter().map(|name| (*name).to_owned()).collect(),
        ..MapGroupEntry::default()
    };
    data.groups.add(&map, group("1", &["a", "b", "piece"]));
    data.groups.add(&map, group("2", &["a"]));
    world.project.parts.insert(data);
    let names = |world: &World| {
        let names = &world.project.parts.get::<MapData>().unwrap().object_names;
        ["a", "b", "c"].map(|name| names.get(&map, name).unwrap_or_default().to_owned())
    };
    let groups = |world: &World| {
        let sorted = |group: &MapGroupEntry| group.objects.iter().cloned().collect::<BTreeSet<_>>();
        world.project.parts.get::<MapData>().unwrap().groups.of(&map).iter().map(sorted).collect::<Vec<_>>()
    };
    let sets =
        |all: [&[&str]; 2]| all.map(|names| names.iter().map(|name| (*name).to_owned()).collect::<BTreeSet<_>>());
    let of = |names: [&str; 3]| names.map(str::to_owned);
    assert_eq!(ChangedLists::unsaved(&world.project, &map), None);

    // They can swap theirs
    let swapped = vec![(a, "b".into()), (b, "a".into())];
    let step = rename(&world.project, swapped, true).unwrap().unwrap();
    world.run(step);
    assert_eq!(names(&world), of(["Dog", "Guard", ""]));
    assert_eq!(groups(&world), sets([&["a", "b", "piece"], &["b"]]));
    world.undo();
    assert_eq!(names(&world), of(["Guard", "Dog", ""]));
    assert_eq!(groups(&world), sets([&["a", "b", "piece"], &["a"]]));

    let step = rename_all(&world.project, &[a], "c", true).unwrap().unwrap();
    world.run(step);
    assert_eq!(names(&world), of(["", "Dog", "Guard"]));
    assert_eq!(groups(&world), sets([&["b", "c", "piece"], &["c"]]));

    // What was changed is written once
    let unsaved = ChangedLists::unsaved(&world.project, &map).unwrap();
    assert!(unsaved.object_names.is_some() && unsaved.groups.is_some());
    unsaved.on_saved()(&mut world.project);
    assert_eq!(ChangedLists::unsaved(&world.project, &map), None);
    let folder = TempFolder(std::env::temp_dir().join(format!("ed-map-actions-{}", std::process::id())));
    fs::create_dir_all(&folder.0).unwrap();
    let descriptor = Descriptor {
        project_type: ProjectType::Undefined,
        project_path: folder.0.display().to_string(),
        data_path: folder.0.display().to_string(),
        ..Descriptor::default()
    };
    let options = OpenOptions { prefer_loose: false, dictionaries: PathBuf::new(), text: english() };
    let files = ProjectFiles::open(&descriptor, &options, |_, _| Ok(())).unwrap().0;
    unsaved.write(&files).unwrap();
    let read = |path: &str| fs::read_to_string(folder.0.join(".smithbox/MSB").join(path)).unwrap();
    assert!(read("Map Groups.json").contains("\"c\""));
    let mut found = Vec::new();
    for entry in walk(&folder.0) {
        let text = fs::read_to_string(&entry).unwrap();
        if text.contains("Guard") {
            found.push(entry);
        }
    }
    assert_eq!(found.len(), 1, "{found:?}");

    // The groups only if the user wants it
    shared.update::<Settings, _>(|all| all.map_editor.MapEditor_MapContentGroup_AutoAdjustName = false);
    let step = rename_all(&world.project, &[piece], "stone", true).unwrap().unwrap();
    world.run(step);
    assert_eq!(groups(&world), sets([&["b", "c", "piece"], &["c"]]));
    assert_eq!(ChangedLists::unsaved(&world.project, &map), None);
}

/// Every file in a folder.
fn walk(folder: &Path) -> Vec<PathBuf> {
    let paths = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    paths.flat_map(|path| if path.is_dir() { walk(&path) } else { vec![path] }).collect()
}

// ---- Steps ----

#[test]
fn a_step_shows_what_it_changed() {
    let mut world = World::new(ProjectType::ER, &[PARTS]);
    let [a, b, piece] = world.ids(["a", "b", "piece"]);
    let select = |world: &mut World, objects: &[u32]| {
        MapViews::update(&mut world.project, VIEW, |view| view.select(objects, SelectMode::Replace)).unwrap();
    };
    let selected = |world: &World| world.project.parts.get::<MapViews>().unwrap().get(VIEW).unwrap().objects().to_vec();
    let shown = |changes: &Changes| changes.reveal.clone().map(|reveal| (reveal.editor, reveal.view, reveal.objects));

    // What is gone isn't selected, whoever follows the step
    select(&mut world, &[a, piece]);
    let step = delete(&world.project, &[a, b], false).unwrap().unwrap().without_selection();
    let done = step.run(&mut world.project).unwrap();
    assert_eq!((shown(&done), selected(&world)), (None, vec![piece]));
    assert_eq!(shown(&world.undo()), None);

    let step = delete(&world.project, &[b, a], false).unwrap().unwrap();
    let done = step.run(&mut world.project).unwrap();
    assert_eq!(shown(&done), Some((EDITOR, VIEW, Vec::new())));
    assert_eq!(shown(&world.undo()), Some((EDITOR, VIEW, vec![b, a])));

    // The copies of a tool that has a name of its own for it
    let copies = duplicate(&world.project, &[a], &DuplicateOptions::default()).unwrap().unwrap();
    let step = copies.step.described(Description::new("Scatter"));
    let done = step.run(&mut world.project).unwrap();
    assert_eq!(shown(&done), Some((EDITOR, VIEW, vec![copies.pairs[0].1])));
    assert_eq!(world.project.steps(history(VIEW)).undo[0].name, "Scatter");
}

#[test]
fn a_value_can_be_shown_before_it_is_set() {
    let mut world = World::new(ProjectType::ER, &[PARTS]);
    let a = world.id("a");
    let before = state(&world.project);
    let step = |world: &World, x: i64| set_field(&world.project, &[a], &path("Position.X"), &Value::I64(x));
    for x in 1..4 {
        world.project.take_back().unwrap();
        let live = step(&world, x).unwrap().unwrap();
        world.project.live(history(VIEW), Box::new(live)).unwrap();
        assert_eq!(world.value(a, "Position.X"), Value::F32(x as f32));
    }
    world.project.take_back().unwrap();
    assert!(state(&world.project) == before);
    let step = step(&world, 3).unwrap().unwrap();
    step.run(&mut world.project).unwrap();
    world.undo();
    assert!(state(&world.project) == before);
    assert!(world.project.undo(history(VIEW)).unwrap().is_none());
}

#[test]
fn several_actions_are_one_step() {
    let (mut world, [_, route, _]) = world_with_routes();
    let enemy = world.id("second");
    let before = state(&world.project);
    let make = |project: &mut Project, field: &str| {
        let Copies { step, pairs } =
            duplicate(project, &[enemy, route], &DuplicateOptions::default())?.expect("there are two");
        step.run(project)?;
        let copies: Vec<_> = pairs.iter().map(|(_, copy)| *copy).collect();
        for (number, copy) in (1..).zip(&copies) {
            if let Some(step) = set_field(project, &[*copy], &path(field), &Value::I64(number))? {
                step.run(project)?;
            }
        }
        Ok(copies)
    };
    let project = &mut world.project;
    let failed = project.group(history(VIEW), Description::new("Duplicate"), |project| make(project, "NPCParamID"));
    assert_eq!(failed.unwrap_err().code, ErrorCode::NotFound);
    assert!(state(project) == before);

    let done = project.group(history(VIEW), Description::new("Duplicate"), |project| make(project, "EntityID"));
    let (copies, changes) = done.unwrap();
    assert_eq!(changes.docs, [world.maps[0]]);
    assert_eq!(world.value(copies[1], "EntityID").as_integer(), Some(2));
    world.undo();
    assert!(state(&world.project) == before);
}

#[test]
fn a_step_that_no_longer_fits_changes_nothing() {
    let (mut world, [_, route, _]) = world_with_routes();
    let [enemy, asset] = world.ids(["second", "first"]);
    let project = &world.project;
    let value = |object, x| NewValue { object, path: path("Position.X"), value: Value::I64(x) };
    let steps = [
        set_fields(project, vec![value(asset, 1), value(enemy, 2)]),
        delete(project, &[asset, enemy], true),
        move_objects(project, &[asset, enemy], &MoveOptions { map: Some(world.maps[1]), ..MoveOptions::default() }),
        reorder(project, &[asset, enemy], Direction::Bottom),
        rename_all(project, &[route, enemy], "name", true),
        change_class(project, &[asset, enemy], &[("Enemy", "DummyEnemy")]),
    ];
    let steps: Vec<_> = steps.into_iter().map(|step| step.unwrap().unwrap()).collect();
    delete(&world.project, &[enemy], false).unwrap().unwrap().run(&mut world.project).unwrap();
    let before = state(&world.project);
    let undo = world.project.steps(history(VIEW)).undo;
    for step in steps {
        let name = step.describe().name;
        assert!(step.run(&mut world.project).is_err(), "{name}");
        assert!(state(&world.project) == before, "{name}");
        assert_eq!(world.project.steps(history(VIEW)).undo, undo);
    }
}

// ---- Objects ----

#[test]
fn objects_that_cannot_be_made_are_refused() {
    let mut world = World::new(ProjectType::ER, &[PARTS]);
    for (kind, class) in [(EntityKind::Part, "Nothing"), (EntityKind::Light, "Enemy"), (EntityKind::Event, "Enemy")] {
        assert_eq!(new_object(world.map(0), kind, class).err().unwrap().code, ErrorCode::Invalid);
    }
    assert!(classes(world.map(0), EntityKind::Light).is_empty());
    let enemy = || new_object(world.map(0), EntityKind::Part, "Enemy").unwrap();
    let make = |fields| create(&world.project, world.maps[0], enemy(), fields, None, None);
    assert!(make(vec![(path("Nothing"), Value::Null)]).is_err());
    assert!(make(vec![(path("NPCParamID"), "text".into())]).is_err());
    assert_eq!(
        create(&world.project, DocId(9999), enemy(), Vec::new(), None, None).err().unwrap().code,
        ErrorCode::NotFound
    );
    let light = NewEntity { kind: EntityKind::Light, data: EntityData::object(Node::default()), children: Vec::new() };
    assert_eq!(add(&world.project, world.maps[0], vec![light], None).err().unwrap().code, ErrorCode::Refused);
    assert!(add(&world.project, world.maps[0], Vec::new(), None).unwrap().is_none());

    // Without a model it keeps the name of a new enemy, or gets the one that the caller wants, if that is free
    let mut made = Vec::new();
    for fields in [vec![], vec![], vec![(path("Name"), "a".into())], vec![(path("Name"), "new".into())]] {
        let enemy = new_object(world.map(0), EntityKind::Part, "Enemy").unwrap();
        let Added { step, objects } =
            create(&world.project, world.maps[0], enemy, fields, None, None).unwrap().unwrap();
        world.run(step);
        made.push(world.map(0).name_of(objects[0]).into_owned());
    }
    assert_eq!(made, ["cXXXX_XXXX", "cXXXX_XXXX_0001", "a_0001", "new"]);
}

#[test]
fn copied_objects_are_put_into_another_map() {
    let (mut world, [_, route, third]) = world_with_routes();
    let enemy = world.id("second");
    let copied = copy_objects(&world.project, &[enemy, route, third]).unwrap();
    // They needn't be there any more
    let step = delete(&world.project, &[enemy, route, third], true).unwrap().unwrap();
    world.run(step);
    let Added { step, objects: copies } = paste(&world.project, &copied, world.maps[1]).unwrap().unwrap();
    assert_eq!(step.describe().name, "Paste 3 objects into m11_00_00_00");
    let reports = world.run(step);
    assert_eq!(reports.applied.reveal.unwrap().objects, copies);
    assert_eq!(reports.undone.reveal.unwrap().objects, [0; 0]);
    let mut texts = world.texts(1);
    texts.sort_unstable();
    assert_eq!(
        texts,
        [
            "Event|PatrolInfo|other",
            "Event|PatrolInfo|route_0001",
            "Event|PatrolInfo|route_0002",
            "Part|Enemy|second_0001|WalkRouteName=route_0001",
        ]
    );
    let nothing = copy_objects(&world.project, &[]).unwrap();
    assert!(paste(&world.project, &nothing, world.maps[1]).unwrap().is_none());
}

#[test]
fn objects_of_two_maps_go_in_one_step() {
    let mut world = World::new(ProjectType::DS3, &[PARTS, "Part|Enemy|c\nPart|Enemy|d"]);
    let [b, c] = world.ids(["b", "c"]);
    let step = delete(&world.project, &[c, b], false).unwrap().unwrap();
    assert_eq!(step.describe().name, "Delete 2 objects");
    let reports = world.run(step);
    assert_eq!(reports.applied.docs, [world.maps[1], world.maps[0]]);
    assert_eq!((world.texts(0).len(), world.texts(1).len()), (3, 1));
    // Nothing is left to delete, and that is said
    assert_eq!(delete(&world.project, &[c, b], false).err().unwrap().code, ErrorCode::NotFound);
    let root = world.map(0).root();
    assert!(delete(&world.project, &[root], false).unwrap().is_none());
    assert!(delete(&world.project, &[], false).unwrap().is_none());
}

/// What a tool does for the user must not make him wait.
#[test]
fn thousands_of_objects_are_copied_at_once() {
    let mut text = String::from("Part|Collision|h000100\nEvent|PatrolInfo|route\nEvent|PatrolInfo|route");
    for index in 0..5000 {
        text.push_str(&format!("\nPart|Enemy|c1000_{index:04}|CollisionPartName=h000100|WalkRouteName=route {{2}}"));
    }
    let mut lines: Vec<_> = text.lines().collect();
    lines.sort_by_key(|line| line.starts_with("Event"));
    let mut world = World::new(ProjectType::ER, &[&lines.join("\n")]);
    let enemies: Vec<_> = world.map(0).objects()[1..5001].to_vec();
    let start = std::time::Instant::now();
    let Copies { step, pairs } = duplicate(&world.project, &enemies, &DuplicateOptions::default()).unwrap().unwrap();
    step.run(&mut world.project).unwrap();
    let time = start.elapsed();
    assert_eq!(world.map(0).name_of(pairs[0].1), "c1000_5000");
    assert_eq!(world.value(pairs[4999].1, "WalkRouteName"), "route {2}".into());
    // It takes some hundredths of a second
    assert!(time.as_secs() < 3, "{time:?}");
}

// ---- Commands ----

/// The commands on the maps with [`ROUTES`].
struct Page {
    host: Arc<Host>,
    id: ProjectId,
    maps: Vec<DocId>,
    routes: [u32; 3],
}

impl Page {
    fn new() -> Self {
        let mut page = Self::with(ProjectType::SDT, &[ROUTES, "Event|PatrolInfo|other"], |_| {});
        page.routes = page.map(0, |map| map.objects()[4..7].try_into().unwrap());
        page
    }

    fn with(game: ProjectType, maps: &[&str], change: impl FnOnce(&mut World)) -> Self {
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        registry.module("ed-map/actions", ed_map::actions::register);
        let host = Host::new(new_shared(), registry);
        let mut world = World::with(host.shared.clone(), game, maps);
        change(&mut world);
        let fill = |project: &mut Project| {
            world.project.id = project.id;
            *project = world.project;
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        Self { host, id, maps: world.maps, routes: [0; 3] }
    }

    fn call(&self, name: &str, args: Json) -> Result<Json> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?.into_json()?;
        Ok(serde_json::from_str(&answer).unwrap())
    }

    /// An edit that does something, with the name of its step.
    fn run(&self, name: &str, args: Json) -> String {
        let changes = self.call(name, args).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(!changes.is_null(), "{name} did nothing");
        self.read(|project| project.steps(history(VIEW)).undo[0].name.clone())
    }

    fn undo(&self) {
        self.host.edit_project(self.id, |project| project.undo(history(VIEW))).unwrap().unwrap();
    }

    fn read<R>(&self, read: impl FnOnce(&Project) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project))).unwrap()
    }

    fn map<R>(&self, index: usize, read: impl FnOnce(&OpenMap) -> R) -> R {
        self.read(|project| read(project.parts.get::<MapSession>().unwrap().map(self.maps[index]).unwrap()))
    }

    fn id(&self, name: &str) -> u32 {
        self.map(0, |map| map.objects().iter().copied().find(|id| map.name_of(*id) == name)).unwrap()
    }
}

#[test]
fn objects_are_edited_by_command() {
    let page = Page::new();
    let [_, _, third] = page.routes;
    let enemies = ["first", "second", "third"].map(|name| page.id(name));
    let state = || page.read(|project| format!("{:?}", state(project)));
    let before = state();

    let classes = page.call("map/object/classes", json!({ "map": page.maps[0] })).unwrap();
    assert_eq!((&classes["parts"][0], &classes["regions"][0]), (&json!("MapPiece"), &json!("InvasionPoint")));
    assert!(classes["events"].as_array().unwrap().contains(&json!("PatrolInfo")));

    let mut create = json!({ "map": page.maps[0], "kind": "Part", "class": "Enemy", "fields": [
        { "kind": "Set", "path": "ModelName", "text": ["c4000"] },
        { "kind": "Set", "path": "Position", "text": ["1", null, "-2.5"] },
    ] });
    assert_eq!(page.run("map/object/create", create.clone()), "Add c4000_0000");
    let created = page.id("c4000_0000");
    let position = page.map(0, |map| map.value(created, "Position")).unwrap();
    assert_eq!(position, Value::Vector3(sb_io::Vector3 { x: 1.0, y: 0.0, z: -2.5 }));
    page.undo();
    create["fields"][1]["text"] = json!(["far"]);
    assert_eq!(page.call("map/object/create", create).unwrap_err().code, ErrorCode::Invalid);

    let copy = json!({ "objects": enemies, "map": page.maps[1], "node": null, "group": false });
    assert_eq!(page.run("map/object/duplicate", copy), "Duplicate 3 objects to m11_00_00_00");
    page.undo();
    let reorder = json!({ "objects": [enemies[2]], "direction": "top" });
    assert_eq!(page.run("map/object/reorder", reorder.clone()), "Reorder third");
    assert_eq!(page.map(0, |map| map.objects()[0]), enemies[2]);
    assert_eq!(page.call("map/object/reorder", reorder).unwrap(), Json::Null);
    page.undo();
    let change = json!({ "objects": enemies, "class": "DummyEnemy" });
    page.run("map/object/change-class", change.clone());
    assert_eq!(page.call("map/object/change-class", change).unwrap(), Json::Null);
    let error = page.call("map/object/change-class", json!({ "objects": enemies, "class": "Other" })).unwrap_err();
    assert_eq!(error.code, ErrorCode::Invalid);
    page.undo();

    // What a deletion breaks, and a move
    let broken =
        page.call("map/object/broken-references", json!({ "objects": [third, enemies[0]], "map": null })).unwrap();
    let expected = json!([{ "object": enemies[2], "path": "WalkRouteName", "name": "route {3}", "target": third }]);
    assert_eq!(broken["references"], expected);
    let question = broken["question"].as_str().unwrap();
    assert!(question.contains("third.WalkRouteName → route {3}") && question.contains('1'), "{question}");
    let args = json!({ "objects": [enemies[2]], "map": page.maps[1] });
    let broken = page.call("map/object/broken-references", args).unwrap();
    assert_eq!(broken["references"], expected);
    assert!(broken["question"].is_string());
    let whole = json!({ "objects": [third, enemies[2]], "map": null });
    let broken = page.call("map/object/broken-references", whole).unwrap();
    assert_eq!(broken, json!({ "references": [], "question": null }));

    let delete = |clear: bool| json!({ "objects": [third], "clearReferences": clear });
    let text = |object| page.map(0, |map| map.value(object, "WalkRouteName")).unwrap();
    assert_eq!(page.run("map/object/delete", delete(false)), "Delete route");
    assert_eq!(text(enemies[2]), "route {3}".into());
    page.undo();
    assert_eq!(page.run("map/object/delete", delete(true)), "Clear 1 references (+1 more)");
    assert_eq!(text(enemies[2]), Value::Null);
    page.undo();
    let args = json!({ "objects": [enemies[2]], "map": page.maps[1], "node": null, "clearReferences": true });
    page.run("map/object/move", args);
    let moved = page.map(1, |map| map.value(enemies[2], "WalkRouteName")).unwrap();
    assert_eq!(moved, Value::Null);
    page.undo();
    assert_eq!(state(), before);

    let gone = json!({ "objects": [99999], "clearReferences": true });
    assert_eq!(page.call("map/object/delete", gone).unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn objects_are_renamed_by_command() {
    let page = Page::new();
    let first = page.id("first");
    let route = || page.map(0, |map| map.value(first, "WalkRouteName")).unwrap();
    let rename = |objects: &[u32], name: &str| json!({ "objects": objects, "name": name });
    let follow = |follow| {
        page.host.shared.update::<Settings, _>(|all| {
            all.map_editor.MapEditor_Properties_Enable_Referenced_Rename = follow;
        });
    };
    follow(true);
    page.run("map/object/rename", rename(&page.routes[..1], "path"));
    assert_eq!(route(), "path".into());
    page.undo();
    follow(false);
    page.run("map/object/rename", rename(&page.routes[..1], "path"));
    assert_eq!(route(), "route".into());
    assert_eq!(page.call("map/object/rename", rename(&page.routes[..1], "path")).unwrap(), Json::Null);
    page.run("map/object/rename", rename(&page.routes, "way"));
    let names = page.map(0, |map| page.routes.map(|id| map.name_of(id).into_owned()));
    assert_eq!(names, ["way_0", "way_1", "way_2"]);
    let error = page.call("map/object/rename", rename(&page.routes[..1], "way_1")).unwrap_err();
    assert_eq!(error.code, ErrorCode::Refused);

    let model =
        json!({ "objects": [first], "edit": { "kind": "Set", "path": "ModelName", "text": ["c1000"] }, "live": false });
    page.run("map/field/edit", model);
    page.run("map/object/rename-after-model", json!({ "objects": [first] }));
    assert_eq!(page.map(0, |map| map.name_of(first).into_owned()), "c1000_0000");
}

#[test]
fn fields_are_edited_by_command() {
    let page = Page::new();
    let enemies = ["first", "second", "third"].map(|name| page.id(name));
    let value = |object, path: &str| page.map(0, |map| map.value(object, path)).unwrap();
    let steps = || page.read(|project| project.steps(history(VIEW)).undo.len());
    let edit = |text: &str, live: bool| {
        let edit = json!({ "kind": "Set", "path": "NPCParamID", "text": [text] });
        json!({ "objects": enemies, "edit": edit, "live": live })
    };
    let old = value(enemies[1], "NPCParamID").as_integer().unwrap();
    for text in ["1", "10"] {
        assert!(!page.call("map/field/edit", edit(text, true)).unwrap().is_null());
        assert_eq!((value(enemies[1], "NPCParamID").as_integer(), steps()), (text.parse().ok(), 0));
    }
    // What was typed back is no step
    assert_eq!(page.call("map/field/edit", edit(&old.to_string(), false)).unwrap(), Json::Null);
    assert_eq!((value(enemies[1], "NPCParamID").as_integer(), steps()), (Some(old), 0));
    page.call("map/field/edit", edit("5", true)).unwrap();
    assert_eq!(page.run("map/field/edit", edit("10", false)), "Set NPCParamID on 3 objects");
    assert_eq!((value(enemies[1], "NPCParamID").as_integer(), steps()), (Some(10), 1));
    page.undo();
    assert_eq!(value(enemies[1], "NPCParamID").as_integer(), Some(old));
    assert_eq!(page.call("map/field/edit", edit("ten", false)).unwrap_err().code, ErrorCode::Invalid);

    let path = "DisplayDataStruct.DrawGroups";
    let groups = |groups: Json| json!({ "groups": [{ "object": enemies[0], "path": path, "groups": groups }] });
    page.run("map/field/set-groups", groups(json!([1, 4_294_967_295_u32])));
    let copy = json!({ "from": enemies[0], "to": enemies, "path": path });
    assert_eq!(page.run("map/field/copy-array", copy.clone()), "Copy values on 3 objects");
    let ids = value(enemies[2], path);
    assert_eq!((ids.item(0), ids.item(1)), (Some(Value::U32(1)), Some(Value::U32(u32::MAX))));
    assert_eq!(page.call("map/field/copy-array", copy).unwrap(), Json::Null);

    let clear = json!({ "fields": [{ "object": enemies[0], "path": "WalkRouteName" }] });
    assert_eq!(page.run("map/field/clear-references", clear), "Clear 1 references");
    assert_eq!(value(enemies[0], "WalkRouteName"), Value::Null);
}
