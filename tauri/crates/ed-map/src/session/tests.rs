use std::sync::Arc;

use sb_contract::list::SelectMode;
use sb_contract::{ErrorCode, Project, ProjectId, Shared};
use sb_edit::Edit;
use sb_fields::Value;
use sb_io::Vector3;
use sb_maps::read::{MapFile, MapInfo};
use sb_msb::{er, Entry, MsbParam};
use sb_project::vfs::VfsPath;

use super::snapshot::Contents;
use super::*;

fn path(text: &str) -> VfsPath {
    VfsPath::new(text).unwrap()
}

/// Two assets and an enemy, a region and an event.
fn map() -> MapFile {
    let mut map = MapFile::new(sb_contract::ProjectType::ER).unwrap();
    let mut add = |param: &str, kind: &str, names: &[&str]| {
        let param: &mut dyn MsbParam = match param {
            "Parts" => map.parts_mut(),
            "Regions" => map.regions_mut(),
            _ => map.events_mut(),
        };
        let kind = param.kinds().iter().position(|k| k.name == kind).unwrap();
        let ty = param.describe_kind(kind).unwrap();
        for name in names {
            let index = param.len();
            param.insert(index, &sb_fields::ObjectValue::new(ty.clone())).unwrap();
            param.entry_mut(index).unwrap().set_name((*name).into());
        }
    };
    add("Parts", "Asset", &["AEG001", "AEG002"]);
    add("Parts", "Enemy", &["c0000"]);
    add("Regions", "Other", &["region"]);
    add("Events", "Other", &["event"]);
    map
}

fn project() -> (Project, DocId) {
    let mut project = Project::new(ProjectId(1), Shared::default());
    project.parts.insert(MapSession::default());
    let id = open(&mut project, "m10_00_00_00");
    (project, id)
}

fn open(project: &mut Project, name: &str) -> DocId {
    let info = MapInfo { name: name.into(), alias: String::new(), path: path(&format!("/map/{name}.msb.dcx")) };
    MapSession::open(project, info, 0, map(), Node::default()).unwrap()
}

fn session(project: &mut Project) -> &mut MapSession {
    project.parts.get_mut::<MapSession>().unwrap()
}

fn names(map: &OpenMap) -> Vec<String> {
    map.objects().iter().map(|id| map.name_of(*id).into_owned()).collect()
}

#[test]
fn objects_follow_each_other_as_in_the_editor() {
    let (mut project, id) = project();
    let session = session(&mut project);
    let map = session.map(id).unwrap();
    assert_eq!(names(map), ["AEG001", "AEG002", "c0000", "region", "event"]);
    let kinds: Vec<_> = map.entries().map(|(_, kind, _)| kind).collect();
    assert_eq!(kinds[2..], [EntityKind::Part, EntityKind::Region, EntityKind::Event]);
    let children = map.entity(map.root()).unwrap().children();
    assert_eq!((children[0], &children[1..]), (map.offset(), map.objects()));
    assert_eq!(map.rest().parts().len(), 0);
    assert_eq!(session.map_of(map.objects()[3]).unwrap().id(), id);
    assert_eq!(map.doc_of(map.objects()[3]), Ok(id));
}

#[test]
fn removed_objects_come_back_to_their_places() {
    let (mut project, id) = project();
    let session = session(&mut project);
    let before = session.map(id).unwrap().clone();
    let [first, _, enemy, _, event] = before.objects()[..] else { panic!() };
    let mut edit = session.edit(id).unwrap();
    let removed = edit.remove(&[event, first, enemy]).unwrap();
    assert_eq!(removed.iter().map(|o| (o.id, o.index)).collect::<Vec<_>>(), [(first, 0), (enemy, 2), (event, 4)]);
    assert_eq!(names(edit.map()), ["AEG002", "region"]);
    assert_eq!(edit.remove(&[first]).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(session.map_of(first).unwrap_err().code, ErrorCode::NotFound);

    let mut edit = session.edit(id).unwrap();
    let mut wrong = removed.clone();
    wrong[2].index = 9;
    assert!(edit.insert(wrong).is_err());
    assert_eq!(edit.map().objects().len(), 2);
    edit.insert(removed.clone()).unwrap();
    assert!(edit.insert(removed).is_err());
    assert!(edit.map().state() == before.state());
    assert_eq!(edit.remove(&[before.root()]).unwrap_err().code, ErrorCode::Invalid);
    assert_eq!(edit.remove(&[before.offset()]).unwrap_err().code, ErrorCode::Invalid);
}

#[test]
fn an_object_goes_to_another_map_with_its_id() {
    let (mut project, first) = project();
    let second = open(&mut project, "m11_00_00_00");
    let session = session(&mut project);
    let id = session.map(first).unwrap().objects()[1];
    let mut moved = session.edit(first).unwrap().remove(&[id]).unwrap();
    moved[0].parent = session.map(second).unwrap().root();
    moved[0].index = 5;
    moved[0].child_index = 6;
    session.edit(second).unwrap().insert(moved).unwrap();
    assert_eq!(session.map_of(id).unwrap().id(), second);
    assert_eq!(names(session.map(second).unwrap())[4..], ["event", "AEG002"]);
}

#[test]
fn fields_and_what_a_copy_shares() {
    let (mut project, id) = project();
    let session = session(&mut project);
    let part = session.map(id).unwrap().objects()[0];
    let saved = session.map(id).unwrap().clone();
    let mut edit = session.edit(id).unwrap();
    let position = Value::Vector3(Vector3::new(1.0, 2.0, 3.0));
    let old = edit.set(part, &"Position".parse().unwrap(), position.clone()).unwrap();
    assert_eq!(old, Value::Vector3(Vector3::default()));
    assert!(edit.set(part, &"Nothing".parse().unwrap(), Value::Null).is_err());
    assert_eq!(edit.map().value(part, "Position"), Ok(position));
    assert_eq!(edit.map().changes(), saved.changes() + 1);
    assert_eq!(saved.value(part, "Position"), Ok(old));
}

#[test]
fn what_an_object_holds_has_its_own_type() {
    let node = Node { name: "node".into(), ..Node::default() };
    let data = EntityData::object(node.clone());
    assert_eq!(data.downcast_ref::<Node>(), Some(&node));
    let (mut project, id) = project();
    let map = session(&mut project).map(id).unwrap();
    let part = map.entity(map.objects()[0]).unwrap().data();
    assert!(part.downcast_ref::<er::parts::Part>().is_some() && part.downcast_ref::<Node>().is_none());
    assert!(data.downcast_ref::<er::parts::Part>().is_none());
    assert!(EntityData::File("m10".into()).downcast_ref::<Node>().is_none());
}

#[test]
fn only_entries_of_the_same_list_and_game_fit() {
    let (mut project, id) = project();
    let session = session(&mut project);
    let map = session.map(id).unwrap();
    let (part, region) = (map.objects()[0], map.objects()[3]);
    let entry = map.entity(part).unwrap().entry().unwrap();
    let kind = entry.kind_index();
    let enemy = entry.to_kind((0..).find(|kind| er::parts::Part::KINDS[*kind].name == "Enemy").unwrap()).unwrap();
    assert!(entry.to_kind(99).is_none());
    let mut edit = session.edit(id).unwrap();
    assert!(edit.replace(region, EntityData::Entry(enemy.clone())).is_err());
    let other = EntityData::entry(sb_msb::sdt::parts::Part::new_of(0));
    assert!(edit.replace(part, other).is_err());
    let old = edit.replace(part, EntityData::Entry(enemy)).unwrap();
    assert_eq!(edit.map().name_of(part), "AEG001");
    let EntityData::Entry(old) = old else { panic!() };
    assert_eq!(old.kind_index(), kind);
}

#[test]
fn order_and_parents() {
    let (mut project, id) = project();
    let session = session(&mut project);
    let mut edit = session.edit(id).unwrap();
    let before = edit.map().objects().to_vec();
    let turned: Vec<_> = before.iter().rev().copied().collect();
    assert!(edit.reorder(before[1..].to_vec()).is_err());
    assert_eq!(edit.reorder(turned.clone()).unwrap(), before);
    assert_eq!(edit.map().objects(), turned);

    let (root, offset) = (edit.map().root(), edit.map().offset());
    assert_eq!(edit.set_parent(before[0], offset, 0).unwrap(), (root, 1));
    assert!(edit.set_parent(before[0], before[0], 0).is_err());
    assert!(edit.set_parent(before[1], offset, 2).is_err());
    assert_eq!(edit.map().entity(offset).unwrap().children(), [before[0]]);
    assert_eq!(edit.set_parent(before[0], root, 1).unwrap(), (offset, 0));
    assert_eq!(edit.map().entity(root).unwrap().children()[1..], before);
}

#[test]
fn a_file_beside_the_msb_is_a_document_of_its_own() {
    let (mut project, id) = project();
    let child = || NewEntity {
        kind: EntityKind::Navmesh,
        data: EntityData::object(Node { name: "inside".into(), ..Node::default() }),
        children: Vec::new(),
    };
    let node = NewNode {
        at_root: false,
        data: EntityData::File("m10_00_00_00_0000".into()),
        kind: EntityKind::Editor,
        children: vec![child(), child()],
    };
    let file = NewFile { kind: FileKind::BTL, path: path("/map/m10/a.btl.dcx"), node: Some(node) };
    let doc = MapSession::open_file(&mut project, id, file.clone()).unwrap();
    assert_eq!(MapSession::open_file(&mut project, id, file).unwrap_err().code, ErrorCode::Conflict);

    let session = session(&mut project);
    let map = session.map(id).unwrap();
    let light = map.objects()[5];
    assert_eq!(map.objects().len(), 7);
    assert_eq!(map.doc_of(light), Ok(doc));
    assert_eq!(map.changes_of(&[light, map.objects()[0]]).unwrap().docs, [doc, id]);
    assert_eq!(map.docs().collect::<Vec<_>>(), [id, doc]);
    let node = map.files()[0].node.unwrap();
    assert_eq!((map.entity(node).unwrap().parent(), map.below(node).len()), (Some(map.offset()), 3));
    assert_eq!((map.name_of(node), map.name_of(light)), ("m10_00_00_00_0000".into(), "inside".into()));
    assert!(session.edit(id).unwrap().remove(&[node]).is_err());

    assert_eq!(MapSession::close(&mut project, id).unwrap(), 0);
    assert!(self::session(&mut project).maps().is_empty() && self::session(&mut project).map_of(light).is_err());
    assert_eq!(project.documents().ids().count(), 0);
}

#[test]
fn what_is_worked_out_lasts_until_the_next_change() {
    struct Names(Vec<String>);
    struct Longest(usize);
    let (mut project, id) = project();
    let session = session(&mut project);
    let look = |map: &OpenMap| map.derived(|map| Names(names(map)));
    let map = session.map(id).unwrap();
    let longest = |map: &OpenMap| map.derived(|map| Longest(look(map).0.iter().map(String::len).max().unwrap_or(0))).0;
    assert_eq!(longest(map), 6);
    let before = look(map);
    assert!(Arc::ptr_eq(&before, &look(map)));
    let copy = map.clone();
    let part = map.objects()[0];

    session.edit(id).unwrap().set(part, &"Name".parse().unwrap(), "AEG001_9000".into()).unwrap();
    let map = session.map(id).unwrap();
    assert_eq!((look(map).0[0].as_str(), longest(map)), ("AEG001_9000", 11));
    assert_eq!((before.0[0].as_str(), look(&copy).0[0].as_str()), ("AEG001", "AEG001"));
}

#[test]
fn views_keep_what_is_selected_until_it_is_gone() {
    let (mut project, id) = project();
    project.parts.insert(MapViews::default());
    let objects = session(&mut project).map(id).unwrap().objects().to_vec();
    let second = MapViews::open(&mut project).unwrap();
    for view in [0, second] {
        let picked = [objects[2], objects[0], objects[2]];
        MapViews::update(&mut project, view, |view| view.select(&picked, SelectMode::Replace)).unwrap();
    }
    MapViews::update(&mut project, 0, |view| view.select(&objects[..2], SelectMode::Toggle)).unwrap();
    let selected =
        |project: &Project, view| project.parts.get::<MapViews>().unwrap().get(view).unwrap().objects().to_vec();
    assert_eq!(selected(&project, 0), [objects[2], objects[1]]);

    MapViews::deselect(&mut project, &[objects[2]]);
    assert_eq!((selected(&project, 0), selected(&project, second)), (vec![objects[1]], vec![objects[0]]));

    assert!(project.parts.get::<MapViews>().unwrap().check_close(0).is_ok());
    MapViews::close(&mut project, second).unwrap();
    assert_eq!(project.parts.get::<MapViews>().unwrap().active(), 0);
    let last = project.parts.get::<MapViews>().unwrap().check_close(0);
    assert_eq!(last.unwrap_err().code, ErrorCode::Refused);
    assert_eq!(MapViews::close(&mut project, 0).unwrap_err().code, ErrorCode::Refused);
}

/// The maps of `sb-maps`, one of every format.
fn every_format() -> impl Iterator<Item = (&'static str, MapFile)> {
    use sb_contract::ProjectType::{AC6, BB, DB_NT, DES, DS1, DS2S, DS3, ER, NR, SDT};
    let formats = [
        ("des", DES),
        ("ds1", DS1),
        ("ds2s", DS2S),
        ("bb", BB),
        ("ds3", DS3),
        ("sdt", SDT),
        ("er", ER),
        ("nr", NR),
        ("ac6", AC6),
        ("db_nt", DB_NT),
    ];
    formats.into_iter().map(|(name, game)| {
        let file = format!("{}/../sb-maps/tests/fixtures/read/{name}_original.msb.dcx", env!("CARGO_MANIFEST_DIR"));
        (name, MapFile::read(game, &std::fs::read(file).unwrap(), &Default::default()).unwrap())
    })
}

#[test]
fn a_map_can_be_read_whatever_name_is_missing() {
    for (format, file) in every_format() {
        let mut project = Project::new(ProjectId(1), Shared::default());
        project.parts.insert(MapSession::default());
        let info = MapInfo { name: "m24_01_00_00".into(), alias: String::new(), path: path("/map/m24_01_00_00.msb") };
        let id = MapSession::open(&mut project, info, 0, file, Node::default()).unwrap();
        let session = session(&mut project);
        let mut names = Vec::new();
        for (object, _, entry) in session.map(id).unwrap().entries() {
            sb_fields::walk(entry, &mut |path, _, value| {
                if value.as_str().is_some() && path.to_string() != "Name" {
                    names.push((object, path.clone()));
                }
            });
        }
        let mut fields = std::collections::BTreeSet::new();
        for (object, field) in names {
            let old = session.edit(id).unwrap().set(object, &field, "gone".into()).unwrap();
            let contents = Contents::new(session.map(id).unwrap());
            if contents.to_file().unwrap().to_bytes().is_err() {
                let bytes = contents.to_readable_bytes().unwrap_or_else(|error| panic!("{format} {field}: {error}"));
                // As if the field had nothing
                session.edit(id).unwrap().set(object, &field, Value::Null).unwrap();
                let empty = Contents::new(session.map(id).unwrap()).to_file().unwrap().to_bytes().unwrap();
                assert!(bytes == empty, "{format} {field}");
                fields.insert(field.to_string());
            }
            session.edit(id).unwrap().set(object, &field, old).unwrap();
        }
        assert!(fields.contains("ModelName") && fields.len() > 2, "{format}: {fields:?}");
    }
}
