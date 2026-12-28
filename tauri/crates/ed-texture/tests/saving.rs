//! Loading and saving when something goes wrong or changes meanwhile, and copies of containers.

mod common;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

use common::{binder, content, tpf, World};
use ed_texture::bank::{pending_file, SavedWithTextures, StoredTpfs};
use sb_assets::Tpf;
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4, Bxf4, DcxType};
use sb_contract::*;
use sb_io::SoulsFile;
use sb_project::vfs::{ProjectFiles, VfsPath};
use serde_json::json;

const PATH: &str = "/chr/c9990.texbnd.dcx";
const DISK: &str = "project/chr/c9990.texbnd.dcx";
const OTHER: &str = "/chr/c9991.texbnd.dcx";
// Listed in ER's dictionary even if the project contains only the data half.
const HEADER: &str = "/menu/71_maptile.tpfbhd";
const DATA: &str = "/menu/71_maptile.tpfbdt";

fn files() -> BTreeMap<String, Vec<u8>> {
    let first = binder(&[("c9990", tpf(&["a", "b"])), ("AM_C9990_d", tpf(&["c"])), ("other", tpf(&["d"]))]);
    let second = binder(&[("c9991", tpf(&["a"]))]);
    [(DISK, first), ("project/chr/c9991.texbnd.dcx", second)].map(|(path, data)| (path.to_owned(), data)).into()
}

fn world() -> World {
    World::new(ProjectType::ER, &files())
}

fn read(world: &World, path: &str) -> Bnd4 {
    Bnd4::from_bytes(&content(&world.disk(path)).1).unwrap()
}

/// The stems of the TPFs on the disk with the names of their textures.
fn on_disk(world: &World, path: &str) -> Vec<(String, Vec<String>)> {
    let names = |file: &BinderFile| {
        let name = file.name.as_deref().unwrap().rsplit('\\').next().unwrap().to_owned();
        let tpf = Tpf::from_bytes(&file.bytes).map(|tpf| tpf.textures).unwrap_or_default();
        (name, tpf.into_iter().map(|texture| texture.name).collect())
    };
    read(world, path).files.iter().map(names).collect()
}

fn change_disk(world: &World, change: impl FnOnce(&mut Vec<BinderFile>)) {
    let mut binder = read(world, DISK);
    change(&mut binder.files);
    put_binder(world, &binder);
}

fn put_binder(world: &World, binder: &Bnd4) {
    let data = sb_containers::compress(&binder.to_bytes().unwrap(), DcxType::DcxDflt11000_44_9).unwrap();
    world.put(DISK, &data);
}

fn hook(world: &World, run: impl Fn(&str) -> Result<()> + Send + Sync + 'static) {
    world.read(|project, _| {
        let files = project.parts.get::<ProjectFiles>().unwrap();
        files.before_write(move |written| written.iter().try_for_each(|(path, _)| run(path.as_str())));
    });
}

fn rename(world: &World, path: &str, tpf: usize, name: &str) {
    let texture = world.tpf(path, tpf).1[0];
    assert!(!world.set(texture, "Name", name).unwrap().is_null());
}

#[test]
fn only_edited_files_are_written_anew() {
    let world = world();
    world.open(PATH);
    // Another program changes one, adds one and puts something else beside them
    let changed = tpf(&["changed"]).to_bytes().unwrap();
    let new = |name: &str, bytes: Vec<u8>| BinderFile::new(FileFlags::FLAG1, 50, Some(name.to_owned()), bytes);
    change_disk(&world, |files| {
        files[2].bytes = changed.clone();
        files.push(new(r"N:\GR\foreign.tpf", tpf(&["f"]).to_bytes().unwrap()));
        files.push(new(r"N:\GR\notes.txt", vec![1, 2, 3]));
    });
    rename(&world, PATH, 0, "renamed");
    world.get("texture/tpf/delete", json!({ "view": 0, "tpf": world.tpf(PATH, 1).0 }));
    assert!(world.save().failed.is_empty());
    let expected = [
        ("c9990.tpf", vec!["renamed", "b"]),
        ("other.tpf", vec!["changed"]),
        ("foreign.tpf", vec!["f"]),
        ("notes.txt", vec![]),
    ];
    let expected =
        expected.map(|(name, textures)| (name.to_owned(), textures.into_iter().map(str::to_owned).collect()));
    assert_eq!(on_disk(&world, DISK), expected);

    // The deleted one is still known after the save
    world.undo();
    world.undo();
    assert_eq!(world.unsaved().len(), 1);
    assert!(world.save().failed.is_empty());
    let names: Vec<_> = on_disk(&world, DISK).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["c9990.tpf", "AM_C9990_d.tpf", "other.tpf", "foreign.tpf", "notes.txt"]);
    assert_eq!(on_disk(&world, DISK)[1].1, ["c"]);
}

#[test]
fn an_unrelated_tpf_emptied_outside_this_editor_stays_empty() {
    let world = world();
    world.open(PATH);
    rename(&world, PATH, 0, "pending");
    change_disk(&world, |files| files[1].bytes.clear());
    let before = read(&world, DISK).files[1].clone();
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    let saved = read(&world, DISK);
    assert_eq!(saved.files[1], before);
    assert_eq!(on_disk(&world, DISK)[0].1, ["pending", "b"]);
    // The open document still has the old contents. Editing those next must conflict.
    rename(&world, PATH, 1, "second");
    assert_external_edit_preserved(&world);
}

#[test]
fn a_save_cannot_restore_an_unrelated_file_removed_or_renamed_in_an_open_binder() {
    for removed in [true, false] {
        let world = world();
        world.open(PATH);
        rename(&world, PATH, 0, "edited");
        change_disk(&world, |files| {
            if removed {
                files.remove(2);
            } else {
                files[2].name = Some(r"N:\GR\renamed.tpf".to_owned());
            }
        });
        let external = world.disk(DISK);
        let report = world.save();
        assert!(report.saved.is_empty());
        assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
        assert_eq!(world.disk(DISK), external);
        assert_eq!(world.unsaved().len(), 1);
    }
}

fn insert_shared_tpf(world: &World) {
    use ed_texture::bank::CopiedTpf;
    use ed_texture::edit::{add_copied_tpfs, history};
    use sb_edit::Edit;
    let doc = world.open(PATH);
    let copy = CopiedTpf {
        name: "shared.tpf".into(),
        tpf: tpf(&["transferred"]),
        compression: DcxType::None,
        binder_compression: DcxType::None,
    };
    world
        .edit(|project| {
            let step = add_copied_tpfs(project, 0, "Map transfer", vec![(doc, copy)])?;
            project.execute(history(0), Box::new(step)).map(drop)
        })
        .unwrap();
}

#[test]
fn copied_textures_use_a_texture_as_the_template_in_mixed_or_empty_binders() {
    for only_metadata in [false, true] {
        let world = world();
        change_disk(&world, |files| {
            if only_metadata {
                files.clear();
            }
            files.insert(0, BinderFile::new(FileFlags::FLAG1, 41, Some("notes.txt".into()), b"notes".to_vec()));
        });
        insert_shared_tpf(&world);
        assert!(world.save().failed.is_empty());
        let files = read(&world, DISK).files;
        assert_eq!(files[0].bytes, b"notes");
        assert!(files.last().unwrap().name.as_deref().unwrap().ends_with("shared.tpf"));
        assert_eq!(on_disk(&world, DISK).last().unwrap().1, ["transferred"]);
    }
}

#[test]
fn transferred_entries_in_binders_without_ids_can_be_edited_again() {
    let world = world();
    let mut binder = read(&world, DISK);
    binder.format.remove(sb_containers::binder::Format::IDS);
    put_binder(&world, &binder);
    insert_shared_tpf(&world);
    assert!(world.save().failed.is_empty());
    rename(&world, PATH, 3, "changed");
    assert!(world.save().failed.is_empty());
    assert_eq!(on_disk(&world, DISK)[3].1, ["changed"]);
    assert!(read(&world, DISK).files.iter().all(|file| file.id == -1));
}

#[test]
fn an_id_table_cannot_appear_or_disappear_during_an_edit_or_recovery() {
    use sb_containers::binder::Format;
    for had_ids in [true, false] {
        let world = world();
        let mut binder = read(&world, DISK);
        binder.format.set(Format::IDS, had_ids);
        put_binder(&world, &binder);
        world.open(PATH);
        rename(&world, PATH, 0, "pending");
        let mut changed = read(&world, DISK);
        changed.format.set(Format::IDS, !had_ids);
        put_binder(&world, &changed);
        assert_external_edit_preserved(&world);
        changed.files[0].bytes = tpf(&["external"]).to_bytes().unwrap();
        put_binder(&world, &changed);
        redirect(&world);
        assert_external_edit_preserved(&world);
        assert!(!world.folder.join(format!("recovered{PATH}")).exists());
    }
}

#[test]
fn a_packed_binder_losing_its_ids_cannot_redirect_an_edit() {
    let world = packed_world(None);
    world.open(HEADER);
    rename(&world, HEADER, 0, "pending");
    let (header, data) = packed("project");
    let mut changed = Bxf4::read(&header, &data).unwrap();
    changed.format.remove(sb_containers::binder::Format::IDS);
    let (header, data) = changed.write().unwrap();
    world.put(&format!("project{HEADER}"), &header);
    world.put(&format!("project{DATA}"), &data);
    let report = world.save();
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(world.disk(&format!("project{HEADER}")), header);
    assert_eq!(world.disk(&format!("project{DATA}")), data);
    assert_eq!(world.unsaved(), [DATA, HEADER]);
}

#[test]
fn an_external_renumbering_cannot_take_a_pending_transfer_id() {
    let world = world();
    insert_shared_tpf(&world);
    change_disk(&world, |files| files[1].id = 3);
    assert_external_edit_preserved(&world);
}

#[test]
fn a_transfer_cannot_replace_a_tpf_added_after_the_packed_binder_was_opened() {
    conflicting_transfer("shared", 50);
}

#[test]
fn a_transfer_cannot_reuse_an_id_added_to_the_packed_binder_by_another_instance() {
    conflicting_transfer("other", 1);
}

fn entry(name: &str, number: i32, texture: &str) -> BinderFile {
    BinderFile::new(FileFlags::FLAG1, number, Some(format!(r"N:\GR\{name}.tpf")), tpf(&[texture]).to_bytes().unwrap())
}

fn packed(other: &str) -> (Vec<u8>, Vec<u8>) {
    Bxf4 { files: vec![entry("existing", 0, "original"), entry("other", 1, other)], ..Bxf4::default() }.write().unwrap()
}

fn packed_world(omit: Option<&str>) -> World {
    let (header, data) = packed("vanilla");
    let mut files = BTreeMap::from([(format!("game{HEADER}"), header), (format!("game{DATA}"), data)]);
    let (header, data) = packed("project");
    for (path, bytes) in [(HEADER, header), (DATA, data)] {
        if Some(path) != omit {
            files.insert(format!("project{path}"), bytes);
        }
    }
    World::new(ProjectType::ER, &files)
}

fn move_aside(world: &World, path: &str) {
    let from = world.folder.join(format!("project{path}"));
    std::fs::rename(&from, world.folder.join(format!("project{path}.old"))).unwrap();
}

#[test]
fn losing_one_half_of_a_project_binder_never_mixes_it_with_game_bytes() {
    for missing in [HEADER, DATA] {
        let world = packed_world(None);
        world.open(HEADER);
        rename(&world, HEADER, 0, "pending");
        move_aside(&world, missing);
        let remaining = if missing == DATA { HEADER } else { DATA };
        let survivor = format!("project{remaining}");
        if remaining == DATA {
            world.put(&survivor, &packed("outside").1);
        }
        let before = world.disk(&survivor);
        for recovery in [false, true] {
            if recovery {
                redirect(&world);
            }
            let report = world.save();
            assert_eq!(report.failed.len(), 1, "{missing} {report:?}");
            assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
            assert_eq!(world.unsaved(), [DATA, HEADER]);
            assert_eq!(world.disk(&survivor), before);
            assert!(!world.folder.join(format!("project{missing}")).exists());
            assert!(!world.folder.join(format!("recovered{HEADER}")).exists());
            assert!(!world.folder.join(format!("recovered{DATA}")).exists());
        }
    }
}

#[test]
fn losing_both_halves_rebuilds_the_edited_pair_including_unchanged_project_textures() {
    for initial in [None, Some(HEADER)] {
        let world = packed_world(initial);
        world.open(HEADER);
        rename(&world, HEADER, 0, "pending");
        if initial.is_none() {
            move_aside(&world, HEADER);
        }
        move_aside(&world, DATA);
        let report = world.save();
        assert!(report.failed.is_empty(), "{report:?}");
        let binder =
            Bxf4::read(&world.disk(&format!("project{HEADER}")), &world.disk(&format!("project{DATA}"))).unwrap();
        assert_eq!(binder.files[0].bytes, tpf(&["pending"]).to_bytes().unwrap());
        assert_eq!(binder.files[1].bytes, tpf(&["project"]).to_bytes().unwrap());
    }
}

#[test]
fn rebuilding_a_lost_pair_preserves_project_ids_and_flags_through_a_second_save() {
    let world = packed_world(None);
    let mut edited = entry("existing", 100, "original");
    edited.flags |= FileFlags::FLAG2;
    let expected_flags = edited.flags;
    let (header, data) = Bxf4 { files: vec![edited], ..Bxf4::default() }.write().unwrap();
    world.put(&format!("project{HEADER}"), &header);
    world.put(&format!("project{DATA}"), &data);
    let (header, data) = Bxf4 {
        files: vec![
            entry("existing", 0, "original"),
            entry("removed", 1, "vanilla"),
            BinderFile::new(FileFlags::FLAG1, 2, Some("game-only.bin".to_owned()), vec![4]),
        ],
        ..Bxf4::default()
    }
    .write()
    .unwrap();
    world.put(&format!("game{HEADER}"), &header);
    world.put(&format!("game{DATA}"), &data);
    world.open(HEADER);
    move_aside(&world, HEADER);
    move_aside(&world, DATA);
    for texture in ["first", "second"] {
        rename(&world, HEADER, 0, texture);
        let report = world.save();
        assert!(report.failed.is_empty(), "{report:?}");
        let binder =
            Bxf4::read(&world.disk(&format!("project{HEADER}")), &world.disk(&format!("project{DATA}"))).unwrap();
        assert_eq!(binder.files.len(), 1);
        let file = &binder.files[0];
        assert_eq!((file.id, file.flags), (100, expected_flags));
        assert_eq!(Tpf::from_bytes(&file.bytes).unwrap().textures[0].name, texture);
    }
}

#[test]
fn lost_binder_refuses_to_drop_non_texture_bytes_loaded_or_preserved_by_a_previous_save() {
    for added_later in [false, true] {
        let world = packed_world(None);
        if added_later {
            world.open(HEADER);
        }
        let (header, data) = packed("project");
        let mut binder = Bxf4::read(&header, &data).unwrap();
        binder.files.push(BinderFile::new(FileFlags::FLAG1, 2, Some("notes.bin".to_owned()), vec![5]));
        let (header, data) = binder.write().unwrap();
        world.put(&format!("project{HEADER}"), &header);
        world.put(&format!("project{DATA}"), &data);
        if !added_later {
            world.open(HEADER);
        }
        rename(&world, HEADER, 0, "first");
        assert!(world.save().failed.is_empty());
        rename(&world, HEADER, 0, "second");
        move_aside(&world, HEADER);
        move_aside(&world, DATA);
        let report = world.save();
        assert_eq!(report.failed.len(), 1, "{report:?}");
        let error = &report.failed[0].error;
        assert_eq!(error.code, ErrorCode::Conflict);
        assert!(error.details.as_deref().unwrap_or_default().contains("Restore the complete project binder"));
        assert_eq!(world.unsaved(), [DATA, HEADER]);
        assert!(!world.folder.join(format!("project{HEADER}")).exists());
        assert!(!world.folder.join(format!("project{DATA}")).exists());
    }
}

#[test]
fn an_external_sibling_can_be_preserved_but_never_recreated_from_stale_editor_data() {
    for revision in ["texture", "unreadable", "empty", "flags", "id"] {
        let world = packed_world(None);
        world.open(HEADER);
        rename(&world, HEADER, 0, "first");
        let (header, data) = packed("project");
        let mut binder = Bxf4::read(&header, &data).unwrap();
        let sibling = &mut binder.files[1];
        match revision {
            "texture" => sibling.bytes = tpf(&["outside"]).to_bytes().unwrap(),
            "unreadable" => sibling.bytes = b"TPF\0broken".to_vec(),
            "empty" => sibling.bytes.clear(),
            "flags" => sibling.flags |= FileFlags::FLAG2,
            "id" => sibling.id += 100,
            _ => unreachable!(),
        }
        let (header, data) = binder.write().unwrap();
        world.put(&format!("project{HEADER}"), &header);
        world.put(&format!("project{DATA}"), &data);
        for next in ["second", "third"] {
            let report = world.save();
            assert!(report.failed.is_empty(), "{revision} {report:?}");
            let saved =
                Bxf4::read(&world.disk(&format!("project{HEADER}")), &world.disk(&format!("project{DATA}"))).unwrap();
            assert_eq!(saved.files[1], binder.files[1]);
            rename(&world, HEADER, 0, next);
        }
        move_aside(&world, HEADER);
        move_aside(&world, DATA);
        let report = world.save();
        assert_eq!(report.failed.len(), 1, "{revision} {report:?}");
        assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
        assert_eq!(world.unsaved(), [DATA, HEADER]);
        assert!(!world.folder.join(format!("project{HEADER}")).exists());
        assert!(!world.folder.join(format!("project{DATA}")).exists());
    }
}

#[test]
fn a_lost_named_pair_keeps_its_own_format_and_both_compression_layers() {
    use sb_containers::binder::Format;

    let world = packed_world(None);
    // The game's ID table matches, but its format cannot retain names.
    let game = Bxf4 { format: Format::IDS, extended: 0, ..Bxf4::default() };
    let (header, data) = game.write().unwrap();
    world.put(&format!("game{HEADER}"), &header);
    world.put(&format!("game{DATA}"), &data);
    let mut file = entry("named", 100, "original");
    file.flags |= FileFlags::COMPRESSED;
    file.compression_type = DcxType::DcxDflt10000_44_9;
    file.bytes = sb_containers::compress(&file.bytes, DcxType::DcxDflt11000_44_9).unwrap();
    let original = Bxf4 {
        files: vec![file],
        version: "07D7R6".to_owned(),
        format: Format::DEFAULT | Format::LONG_OFFSETS,
        unicode: false,
        ..Bxf4::default()
    };
    let (header, data) = original.write().unwrap();
    world.put(&format!("project{HEADER}"), &header);
    world.put(&format!("project{DATA}"), &data);
    let stored = StoredTpfs::open(&world.cx(), &VfsPath::new(HEADER).unwrap()).unwrap();
    let transfer = stored.read(&stored.files()[0]).unwrap();
    assert_eq!(transfer.binder_compression, DcxType::DcxDflt10000_44_9);
    assert_eq!(transfer.compression, DcxType::DcxDflt11000_44_9);
    world.open(HEADER);
    move_aside(&world, HEADER);
    move_aside(&world, DATA);
    for name in ["first", "second"] {
        rename(&world, HEADER, 0, name);
        let report = world.save();
        assert!(report.failed.is_empty(), "{report:?}");
        let saved =
            Bxf4::read(&world.disk(&format!("project{HEADER}")), &world.disk(&format!("project{DATA}"))).unwrap();
        assert_eq!(saved.version, original.version);
        assert_eq!(saved.format, original.format);
        assert_eq!(saved.unicode, original.unicode);
        let member = &saved.files[0];
        assert_eq!(member.name, original.files[0].name);
        assert_eq!(member.id, 100);
        assert_eq!(member.flags, original.files[0].flags);
        assert_eq!(member.compression_type, DcxType::DcxDflt10000_44_9);
        let (codec, bytes) = content(&member.bytes);
        assert_eq!(codec, DcxType::DcxDflt11000_44_9);
        assert_eq!(Tpf::from_bytes(&bytes).unwrap().textures[0].name, name);
    }
}

#[test]
fn a_missing_project_only_binder_preserves_the_saved_member_codec_and_header() {
    let world = world();
    let mut binder = read(&world, DISK);
    binder.files[1].flags |= FileFlags::COMPRESSED;
    binder.files[1].compression_type = DcxType::DcxDflt10000_44_9;
    put_binder(&world, &binder);
    let stored = StoredTpfs::open(&world.cx(), &VfsPath::new(PATH).unwrap()).unwrap();
    let transfer = stored.read(&stored.files()[1]).unwrap();
    assert_eq!(transfer.binder_compression, DcxType::DcxDflt10000_44_9);
    assert_eq!(transfer.compression, DcxType::None);
    world.open(PATH);
    // Another writer changed the container header. A normal save retains it.
    binder.version = "07D7R6".to_owned();
    put_binder(&world, &binder);
    rename(&world, PATH, 0, "first");
    assert!(world.save().failed.is_empty());
    move_aside(&world, PATH);
    rename(&world, PATH, 0, "second");
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    let saved = read(&world, DISK);
    assert_eq!(saved.version, binder.version);
    assert_eq!(saved.files[1], binder.files[1]);
    assert_eq!(on_disk(&world, DISK)[0].1, ["second", "b"]);
    assert_eq!(content(&world.disk(DISK)).0, DcxType::DcxDflt11000_44_9);
}

#[test]
fn a_project_override_added_after_discovery_supplies_the_actual_opened_members() {
    let path = "/chr/c2010_h.texbnd.dcx";
    let data = |name: &str| binder(&[("existing", tpf(&["original"])), ("other", tpf(&[name]))]);
    let world = World::new(ProjectType::ER, &BTreeMap::from([(format!("game{path}"), data("game"))]));
    let disk = format!("project{path}");
    world.put(&disk, &data("project"));
    world.open(path);
    assert_eq!(world.get("texture/container/state", json!({ "path": path }))["isOwn"], true);
    rename(&world, path, 0, "edited");
    move_aside(&world, path);
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    let saved = on_disk(&world, &disk);
    assert_eq!(saved[0].1, ["edited"]);
    assert_eq!(saved[1].1, ["project"]);
}

#[test]
fn a_partial_overlay_can_be_read_and_copied_verbatim_but_not_rebuilt_by_a_dirty_save() {
    for missing in [HEADER, DATA] {
        let world = packed_world(Some(missing));
        world.open(HEADER);
        rename(&world, HEADER, 0, "pending");
        let report = world.save();
        assert_eq!(report.failed.len(), 1, "{missing} {report:?}");
        assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
        assert!(!world.folder.join(format!("project{missing}")).exists());
        world.undo();
        world.get("texture/container/copy-to-project", json!({ "path": HEADER }));
        assert_eq!(world.disk(&format!("project{missing}")), world.disk(&format!("game{missing}")));
        let other = if missing == HEADER { DATA } else { HEADER };
        let original = packed("project");
        assert_eq!(world.disk(&format!("project{other}")), if other == DATA { original.1 } else { original.0 });
    }
}

#[test]
fn copying_a_packed_binder_cannot_replace_a_racing_project_half() {
    let world = packed_world(Some(HEADER));
    let target = world.folder.join(format!("project{DATA}"));
    hook(&world, move |path| {
        if path == HEADER {
            std::fs::write(&target, b"outside").unwrap();
        }
        Ok(())
    });
    let error = world.call("texture/container/copy-to-project", json!({ "path": HEADER })).unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    assert!(!world.folder.join(format!("project{HEADER}")).exists());
    assert_eq!(world.disk(&format!("project{DATA}")), b"outside");
}

fn conflicting_transfer(name: &str, id: i32) {
    use ed_texture::bank::CopiedTpf;
    use ed_texture::edit::{add_copied_tpfs, history};
    use sb_edit::Edit;

    const HEADER: &str = "/map/m10/m10_0000.tpfbhd";
    const DATA: &str = "/map/m10/m10_0000.tpfbdt";
    let mut binder = Bxf4 { files: vec![entry("existing", 0, "original")], ..Bxf4::default() };
    let (header, data) = binder.write().unwrap();
    let header_path = format!("project{HEADER}");
    let data_path = format!("project{DATA}");
    let files = BTreeMap::from([(header_path.clone(), header), (data_path.clone(), data)]);
    let world = World::new(ProjectType::ER, &files);
    let doc = world.open(HEADER);
    let copy = CopiedTpf {
        name: "shared.tpf".into(),
        tpf: tpf(&["from_map"]),
        compression: DcxType::None,
        binder_compression: DcxType::None,
    };
    world
        .edit(|project| {
            let step = add_copied_tpfs(project, 0, "Map transfer", vec![(doc, copy)])?;
            project.execute(history(0), Box::new(step)).map(drop)
        })
        .unwrap();

    // A second instance claims the planned name or ID before the transfer's save reservation.
    binder.files.push(entry(name, id, "from_other_project"));
    let (header, data) = binder.write().unwrap();
    world.put(&header_path, &header);
    world.put(&data_path, &data);
    world.events();
    let report = sb_edit::save(&world.cx(), |project| Ok(vec![pending_file(project, doc)?])).unwrap();
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert!(report.saved.is_empty());
    assert_eq!(world.unsaved(), [DATA, HEADER]);
    assert_eq!(world.disk(&header_path), header);
    assert_eq!(world.disk(&data_path), data);
    assert!(!world.events().iter().any(|event| matches!(event, Event::TexturesSaved(_))));
    // A plain Texture Editor save cannot bypass the same conflict.
    assert_eq!(world.save().failed[0].error.code, ErrorCode::Conflict);
    world.undo();
    assert!(world.unsaved().is_empty());
}

#[test]
fn a_renamed_tpf_conflicts_with_a_new_name_even_in_another_folder_or_case() {
    let world = world();
    world.open(PATH);
    let tpf_id = world.tpf(PATH, 0).0;
    world.get("texture/tpf/rename", json!({ "view": 0, "tpf": tpf_id, "name": "brick" }));
    change_disk(&world, |files| {
        files.push(BinderFile::new(
            FileFlags::FLAG1,
            50,
            Some("Elsewhere/BRICK.TPF.DCX".into()),
            tpf(&["outside"]).to_bytes().unwrap(),
        ));
    });
    let before = world.disk(DISK);
    let report = world.save();
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert!(report.failed[0].error.details.as_deref().unwrap().contains("BRICK.TPF.DCX"));
    assert_eq!(world.disk(DISK), before);
    assert_eq!(world.unsaved().len(), 1);
}

fn assert_external_edit_preserved(world: &World) {
    let before = world.disk(DISK);
    world.events();
    let report = world.save();
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert!(report.saved.is_empty());
    assert_eq!(world.disk(DISK), before);
    assert_eq!(world.unsaved().len(), 1);
    assert!(!world.events().iter().any(|event| matches!(event, Event::TexturesSaved(_))));
}

#[test]
fn deleting_a_tpf_cannot_drop_an_identically_named_file_inserted_ahead_of_it() {
    let world = world();
    world.open(PATH);
    world.get("texture/tpf/delete", json!({ "view": 0, "tpf": world.tpf(PATH, 0).0 }));
    change_disk(&world, |files| {
        let mut extra = files[0].clone();
        extra.bytes = tpf(&["inserted"]).to_bytes().unwrap();
        files.insert(0, extra);
    });
    assert_external_edit_preserved(&world);
}

fn with_duplicate_tpfs() -> World {
    let world = world();
    change_disk(&world, |files| {
        files[2].id = files[0].id;
        files[2].name = files[0].name.clone();
    });
    world.open(PATH);
    world
}

#[test]
fn reordered_duplicates_cannot_redirect_an_edit_even_when_both_binder_ids_match() {
    let world = with_duplicate_tpfs();
    rename(&world, PATH, 0, "renamed");
    change_disk(&world, |files| files.swap(0, 2));
    assert_external_edit_preserved(&world);
}

#[test]
fn existing_duplicate_names_and_ids_survive_edits_saves_deletion_and_undo() {
    let world = with_duplicate_tpfs();
    rename(&world, PATH, 0, "edited");
    assert!(world.save().failed.is_empty());
    let first = read(&world, DISK).files;
    assert_eq!(first[0].id, first[2].id);
    assert_eq!(first[0].name, first[2].name);
    assert_eq!(on_disk(&world, DISK)[0].1, ["edited", "b"]);
    assert_eq!(on_disk(&world, DISK)[2].1, ["d"]);
    world.get("texture/tpf/delete", json!({ "view": 0, "tpf": world.tpf(PATH, 0).0 }));
    assert!(world.save().failed.is_empty());
    assert_eq!(on_disk(&world, DISK)[1].1, ["d"]);
    world.undo();
    assert!(world.save().failed.is_empty());
    let restored = read(&world, DISK).files;
    assert_eq!(restored[0].id, restored[2].id);
    assert_eq!(restored[0].name, restored[2].name);
    assert_eq!(restored[0].bytes, first[0].bytes);
    assert_eq!(restored[2].bytes, first[2].bytes);
}

#[test]
fn an_external_edit_to_the_same_tpf_blocks_save_until_the_original_is_restored() {
    let world = world();
    world.open(PATH);
    let original = world.disk(DISK);
    rename(&world, PATH, 0, "pending");
    change_disk(&world, |files| files[0].bytes = tpf(&["external"]).to_bytes().unwrap());
    assert_external_edit_preserved(&world);
    world.put(DISK, &original);
    assert!(world.save().failed.is_empty());
    assert_eq!(on_disk(&world, DISK)[0].1, ["pending", "b"]);
}

#[test]
fn a_binder_replaced_during_encoding_is_left_intact() {
    let world = world();
    world.open(PATH);
    rename(&world, PATH, 0, "pending");
    let mut external = read(&world, DISK);
    external.files[2].bytes = tpf(&["their new texture"]).to_bytes().unwrap();
    let external = external.to_bytes().unwrap();
    let live = world.folder.join(DISK);
    let revision = external.clone();
    hook(&world, move |path| {
        if path == PATH {
            std::fs::write(&live, &revision).unwrap();
        }
        Ok(())
    });
    let report = world.save();
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(world.disk(DISK), external);
    assert_eq!(world.unsaved(), [PATH]);
}

fn redirect(world: &World) {
    let folder = world.folder.join("recovered");
    world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().redirect_writes(&folder).unwrap());
}

#[test]
fn an_externally_changed_loose_tpf_can_be_saved_only_to_recovery() {
    let path = "/menu/hi/01_common.tpf.dcx";
    let disk = format!("project{path}");
    let mut files = files();
    files.insert(format!("game{path}"), tpf(&["a", "b"]).to_bytes().unwrap());
    let world = World::new(ProjectType::ER, &files);
    world.open(path);
    rename(&world, path, 0, "pending");
    let external = tpf(&["external"]).to_bytes().unwrap();
    world.put(&disk, &external);
    assert_eq!(world.save().failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(world.disk(&disk), external);
    assert_eq!(world.unsaved(), [path]);
    redirect(&world);
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    assert_eq!(world.disk(&disk), external);
    let copy = world.disk(&format!("recovered{path}"));
    let saved = Tpf::from_bytes(&content(&copy).1).unwrap();
    assert_eq!(saved.textures[0].name, "pending");
    assert_eq!(saved.textures[1].name, "b");
}

#[test]
fn recovery_writes_a_changed_tpf_beside_the_external_revision_and_keeps_other_tpfs() {
    let world = world();
    world.open(PATH);
    rename(&world, PATH, 0, "pending");
    change_disk(&world, |files| {
        files[0].bytes = tpf(&["external"]).to_bytes().unwrap();
        files[2].bytes = tpf(&["theirs"]).to_bytes().unwrap();
    });
    assert_external_edit_preserved(&world);
    let original = world.disk(DISK);
    redirect(&world);
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    assert_eq!(world.disk(DISK), original);
    let copy = on_disk(&world, &format!("recovered{PATH}"));
    assert_eq!(copy[0].1, ["pending", "b"]);
    assert_eq!(copy[2].1, ["theirs"]);
    assert!(world.unsaved().is_empty());
}

#[test]
fn recovery_cannot_reclaim_a_deleted_tpf_recreated_with_its_old_id_and_name() {
    let world = world();
    world.open(PATH);
    let mut other = read(&world, DISK).files[1].clone();
    world.get("texture/tpf/delete", json!({ "view": 0, "tpf": world.tpf(PATH, 1).0 }));
    assert!(world.save().failed.is_empty());
    other.name = other.name.map(|name| name.to_lowercase());
    other.bytes = tpf(&["external"]).to_bytes().unwrap();
    change_disk(&world, |files| files.push(other));
    world.undo();
    assert_external_edit_preserved(&world);
    redirect(&world);
    assert_external_edit_preserved(&world);
    assert!(!world.folder.join("recovered").join(PATH.trim_start_matches('/')).exists());
}

#[test]
fn recovery_still_checks_tpf_identity_and_deletion() {
    for scenario in ["duplicates", "renumbered", "deletion", "flags"] {
        let world = if scenario == "duplicates" {
            with_duplicate_tpfs()
        } else {
            let world = world();
            world.open(PATH);
            world
        };
        if scenario == "deletion" {
            world.get("texture/tpf/delete", json!({ "view": 0, "tpf": world.tpf(PATH, 0).0 }));
        } else {
            rename(&world, PATH, 0, "pending");
        }
        change_disk(&world, |files| {
            files[0].bytes = tpf(&["external"]).to_bytes().unwrap();
            match scenario {
                "renumbered" => files[0].id += 300,
                "flags" => files[0].flags ^= FileFlags::FLAG1,
                _ => {}
            }
        });
        redirect(&world);
        assert_external_edit_preserved(&world);
        assert!(!world.folder.join("recovered").join(PATH.trim_start_matches('/')).exists());
    }
}

#[test]
fn adding_or_duplicating_cannot_reuse_the_largest_binder_id() {
    let world = world();
    change_disk(&world, |files| files[0].id = i32::MAX);
    let doc = world.open(PATH);
    let tpf = world.tpf(PATH, 0).0;
    let add = world.call("texture/tpf/add-empty", json!({ "view": 0, "doc": doc, "like": null }));
    let duplicate = world.call("texture/tpf/duplicate", json!({ "view": 0, "tpf": tpf }));
    assert_eq!(add.unwrap_err().code, ErrorCode::Invalid);
    assert_eq!(duplicate.unwrap_err().code, ErrorCode::Invalid);
    assert!(world.unsaved().is_empty());
}

#[test]
fn unrelated_external_duplicate_occurrences_survive_repeated_saves() {
    let world = world();
    world.open(PATH);
    change_disk(&world, |files| {
        let mut extra = files[2].clone();
        extra.id = 40;
        extra.bytes = tpf(&["external"]).to_bytes().unwrap();
        files.push(extra);
    });
    for name in ["one", "two"] {
        rename(&world, PATH, 0, name);
        assert!(world.save().failed.is_empty());
        let contents = on_disk(&world, DISK);
        assert_eq!(contents.len(), 4);
        assert_eq!(contents[0].1, [name, "b"]);
        assert_eq!(contents[2].1, ["d"]);
        assert_eq!(contents[3].1, ["external"]);
    }
}

#[test]
fn a_container_that_cannot_be_written_stays_unsaved() {
    let world = world();
    world.open(OTHER);
    rename(&world, OTHER, 0, "x");
    world.open(PATH);
    rename(&world, PATH, 0, "x");
    let before = world.files();
    hook(&world, |path| if path.contains("c9990") { Err(AppError::refused("in use")) } else { Ok(()) });
    let report = world.save();
    assert_eq!((report.saved.len(), report.failed.len()), (1, 1));
    assert_eq!(report.failed[0].error.message, "in use");
    assert_eq!(world.unsaved().len(), 1);
    assert_eq!(world.disk(DISK), before[DISK]);
    hook(&world, |_| Ok(()));
    assert!(world.save().failed.is_empty());
    assert_eq!(on_disk(&world, DISK)[0].1, ["x", "b"]);
}

#[test]
fn an_edit_during_a_save_stays_unsaved() {
    let world = world();
    world.open(PATH);
    rename(&world, PATH, 0, "first");
    let texture = world.tpf(PATH, 0).1[0];
    let (host, id, is_done) = (Arc::downgrade(&world.host), world.id, AtomicBool::new(false));
    hook(&world, move |_| {
        if is_done.swap(true, Relaxed) {
            return Ok(());
        }
        let args = json!({ "view": 0, "texture": texture });
        let call = Call { name: "texture/entry/duplicate".to_owned(), project: Some(id), args };
        host.upgrade().unwrap().call(call).map(drop)
    });
    world.events();
    assert!(world.save().failed.is_empty());
    assert_eq!(on_disk(&world, DISK)[0].1, ["first", "b"]);
    assert_eq!(world.unsaved().len(), 1);
    let saved = world.events().into_iter().filter_map(|event| match event {
        Event::TexturesSaved(saved) => Some(saved.files),
        _ => None,
    });
    assert_eq!(saved.collect::<Vec<_>>(), [[PATH]]);
    assert!(world.save().failed.is_empty());
    assert_eq!(on_disk(&world, DISK)[0].1, ["first", "first_copy", "b"]);
}

#[test]
fn other_editors_save_one_container() {
    let world = world();
    world.open(OTHER);
    rename(&world, OTHER, 0, "x");
    let doc = world.open(PATH);
    rename(&world, PATH, 0, "x");
    let report = sb_edit::save(&world.cx(), |project| Ok(vec![pending_file(project, doc)?])).unwrap();
    assert!(report.failed.is_empty());
    assert_eq!(on_disk(&world, DISK)[0].1, ["x", "b"]);
    assert_eq!(world.unsaved().len(), 1);
}

#[test]
fn unreadable_tpfs_are_kept() {
    let mut files = files();
    let mut broken = Bnd4::from_bytes(&content(&files[DISK]).1).unwrap();
    broken.files[1].bytes = b"TPF\0broken".to_vec();
    files.insert(DISK.to_owned(), broken.to_bytes().unwrap());
    let world = World::new(ProjectType::ER, &files);
    world.open(PATH);
    let state = world.get("texture/container/state", json!({ "path": PATH }));
    let unreadable: Vec<_> = state["tpfs"].as_array().unwrap().iter().map(|tpf| tpf["unreadable"] == true).collect();
    assert_eq!(unreadable, [false, true, false]);
    rename(&world, PATH, 0, "x");
    assert!(world.save().failed.is_empty());
    let saved = read(&world, DISK);
    assert_eq!(saved.files[1].bytes, b"TPF\0broken");
    assert_eq!(saved.files[2].bytes, broken.files[2].bytes);
}

#[test]
fn copies_go_into_the_project() {
    let data = files().remove(DISK).unwrap();
    // As the list of the game's files has it
    let world =
        World::new(ProjectType::ER, &BTreeMap::from([("game/chr/c2010_h.texbnd.dcx".to_owned(), data.clone())]));
    let path = "/chr/c2010_h.texbnd.dcx";
    world.open(path);
    let is_own = || world.get("texture/container/state", json!({ "path": path }))["isOwn"] == true;
    assert!(!is_own());
    world.get("texture/container/copy-to-project", json!({ "path": path }));
    assert!(is_own());
    assert_eq!(world.disk("project/chr/c2010_h.texbnd.dcx"), data);

    // Unsaved edits are in the copy, but the first one isn't saved with it
    rename(&world, path, 0, "x");
    let copy = json!({ "path": path, "name": "c9995" });
    assert_eq!(world.get("texture/container/copy-as", copy.clone()), "/chr/c9995.texbnd.dcx");
    assert_eq!(on_disk(&world, "project/chr/c9995.texbnd.dcx")[0].1, ["x", "b"]);
    assert_eq!(world.disk("project/chr/c2010_h.texbnd.dcx"), data);
    assert_eq!(world.unsaved().len(), 1);
    assert!(world.call("texture/container/copy-as", copy).is_err());
    world.open("/chr/c9995.texbnd.dcx");

    // One with edits is saved
    world.get("texture/container/copy-to-project", json!({ "path": path }));
    assert_eq!(on_disk(&world, "project/chr/c2010_h.texbnd.dcx")[0].1, ["x", "b"]);
    assert!(world.unsaved().is_empty());
    assert_eq!(world.disk("game/chr/c2010_h.texbnd.dcx"), data);
}

#[test]
fn files_in_a_copy_get_its_name() {
    let world = world();
    world.get("texture/container/copy-as", json!({ "path": PATH, "name": "c1" }));
    let names: Vec<_> = on_disk(&world, "project/chr/c1.texbnd.dcx").into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["c1.tpf", "AM_c1_d.tpf", "other.tpf"]);
}

/// Something else of the editor, such as the layouts.
struct Layouts(AtomicBool);

impl SavedWithTextures for Layouts {
    fn load(&self, _: &TaskContext) -> Result<()> {
        self.0.store(true, Relaxed);
        Ok(())
    }

    fn unsaved(&self, _: &Project) -> Vec<UnsavedFile> {
        Vec::new()
    }

    fn pending_files(&self, _: &Project) -> Result<Vec<sb_edit::PendingFile>> {
        Ok(vec![sb_edit::PendingFile::new("layout", Vec::new(), Vec::new(), |_| Ok(()))])
    }

    fn mark_unsaved(&self, _: &mut Project) {}
}

#[test]
fn other_parts_are_loaded_and_saved_too() {
    let layouts = Arc::new(Layouts(AtomicBool::new(false)));
    let service = layouts.clone();
    let world = World::with(ProjectType::ER, &files(), move |r| r.service::<dyn SavedWithTextures>(service));
    assert!(layouts.0.load(Relaxed));
    assert_eq!(world.save().saved, ["layout"]);
}

#[test]
fn map_port_refresh_preserves_texture_occurrences_and_rejects_dirty_or_packed_documents() {
    use ed_texture::bank::TextureBank;
    use sb_project::vfs::VfsPath;
    let path = "/menu/hi/01_common.tpf.dcx";
    let vfs = VfsPath::new(path).unwrap();
    let mut files = files();
    files.insert(format!("game{path}"), tpf(&["A", "a", "b", "old"]).to_bytes().unwrap());
    let w = World::new(ProjectType::ER, &files);
    w.open(PATH);
    assert!(w.edit(|p| TextureBank::replace_saved_tpf(p, &VfsPath::new(PATH)?, None)).is_err());
    let doc = w.open(path);
    let (id, ids) = w.tpf(path, 0);
    let changed = || Some((tpf(&["B", "new", "a", "A"]), DcxType::None));
    assert!(!w.set(ids[2], "Name", "changed").unwrap().is_null());
    assert!(w.edit(|p| TextureBank::replace_saved_tpf(p, &vfs, changed())).is_err());
    assert_eq!(w.names(id)[2], "changed");
    w.undo();
    w.get("texture/view/select-texture", json!({"view":0,"texture":ids[3]}));
    w.edit(|p| TextureBank::replace_saved_tpf(p, &vfs, changed())).unwrap();
    let (after, next) = w.tpf(path, 0);
    assert_eq!(w.container(path).doc, doc);
    assert_eq!(after, id);
    assert_eq!((next[0], next[2], next[3]), (ids[2], ids[0], ids[1]));
    assert!(!ids.contains(&next[1]));
    assert_eq!(w.names(id), ["B", "new", "a", "A"]);
    assert_ne!(w.shown(0).2, Some(ids[3]));
    assert!(w.unsaved().is_empty());
}
