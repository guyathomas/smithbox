// ---- what random projects don't show

fn hand(name: &str) -> World {
    let case: Case2 = serde_json::from_slice(&fs::read(format!("/tmp/check-ed-a/hand/{name}.json")).unwrap()).unwrap();
    let files = case.files.iter().map(|(path, data)| (path.clone(), from_base64(data))).collect();
    World::new(game(&case.game), &files)
}

/// A project's bank that couldn't be written the first time, after the streamed file was: is the sound whole in it after the second save?
#[test]
fn second_try() {
    let world = hand("w9011");
    let in_the_way = world.folder.join("project/sd/cs_smain.bnk.prev");
    fs::create_dir_all(in_the_way.join("folder")).unwrap();
    world.revert("/cs_main.bnk", 500);
    let report = world.save();
    println!("SECOND report {report:?} edits {}", world.call("sound/overview", Value::Null)["editCount"]);
    println!("SECOND first save failed {:?}", report.failed.iter().map(|f| (&f.name, &f.error.message)).collect::<Vec<_>>());
    fs::remove_dir_all(&in_the_way).unwrap();
    let report = world.save();
    let read = |path: &str| fs::read(world.folder.join(path)).unwrap().len();
    println!("SECOND second save failed {:?}, cs_main {}, cs_smain {}, game's {}", report.failed.len(), read("project/sd/cs_main.bnk"), read("project/sd/cs_smain.bnk"), read("game/cs_main.bnk"));
    assert_eq!(read("project/sd/cs_smain.bnk"), read("project/sd/cs_main.bnk"));
}

/// The bank loses the sound outside of the program after it was opened. Can the edit be saved?
#[test]
fn stuck_edit() {
    let world = hand("w9005");
    let id = world.sound("/cs_main.bnk", 11);
    fs::copy(world.folder.join("game/cs_main.bnk"), world.folder.join("keep")).unwrap();
    let case: Case2 = serde_json::from_slice(&fs::read("/tmp/check-ed-a/hand/w9005.json").unwrap()).unwrap();
    let write = case.rounds[0].ops[0].split('|').collect::<Vec<_>>();
    fs::write(world.folder.join(write[1]), from_base64(write[2])).unwrap();
    world.task("sound/revert", json!({ "history": HISTORY, "sound": id }));
    for round in 0..3 {
        let report = world.save();
        let overview = world.call("sound/overview", Value::Null);
        let is_unsaved = world.read(|project, sounds| project.documents().is_unsaved(sounds.edits_doc()));
        println!("STUCK save {round}: report {report:?}, editCount {}, filesToSave {}, unsaved files {:?}, document unsaved {is_unsaved}", overview["editCount"], overview["filesToSave"], world.unsaved());
    }
}
