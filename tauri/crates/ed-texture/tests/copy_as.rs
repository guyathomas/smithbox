//! An outside writer can create the selected destination while Copy As is preparing its bytes.
mod common;

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Write;

use common::{binder, tpf, World};
use sb_contract::{ErrorCode, Event, ProjectType};
use sb_io::SoulsFile;
use sb_project::vfs::ProjectFiles;
use serde_json::json;

fn racing_copy(source: &str, target: &str, original: Vec<u8>) {
    let original_path = format!("project{source}");
    let copied_path = format!("project{target}");
    let initial = BTreeMap::from([(original_path.clone(), original.clone())]);
    let world = World::new(ProjectType::ER, &initial);
    world.open(source);
    let texture = world.tpf(source, 0).1[0];
    world.set(texture, "Name", "unsaved").unwrap();
    let destination = world.folder.join(&copied_path);
    let target = target.to_owned();
    world.read(|project, _| {
        let files = project.parts.get::<ProjectFiles>().unwrap();
        files.before_write(move |writes| {
            assert_eq!(writes.len(), 1);
            assert_eq!(writes[0].0.as_str(), target);
            // The preflight already accepted this name. An independent file
            // creator bypasses this project's save reservation.
            std::thread::scope(|scope| {
                scope.spawn(|| File::create_new(&destination)?.write_all(b"other writer")).join().unwrap()
            })?;
            Ok(())
        });
    });

    world.events();
    let error = world.call("texture/container/copy-as", json!({ "path": source, "name": "c9995" })).unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    assert_eq!(world.disk(&copied_path), b"other writer");
    assert_eq!(world.disk(&original_path), original);
    assert_eq!(world.unsaved().len(), 1);
    assert!(!world.events().iter().any(|event| matches!(event, Event::TexturesSaved(_))));
}

#[test]
fn a_racing_writer_keeps_its_binder() {
    racing_copy("/chr/c9990.texbnd.dcx", "/chr/c9995.texbnd.dcx", binder(&[("c9990", tpf(&["original"]))]));
}

#[test]
fn a_racing_writer_keeps_its_loose_texture() {
    racing_copy("/menu/hi/01_common.tpf.dcx", "/menu/hi/c9995.tpf.dcx", tpf(&["original"]).to_bytes().unwrap());
}
