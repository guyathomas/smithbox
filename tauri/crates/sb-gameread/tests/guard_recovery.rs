//! In a program of its own: whether it saves after a crash is one flag for the whole program.

use std::fs;
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use sb_contract::*;
use sb_core::app_host::testing::start_in;
use sb_edit::{is_recovering, recover, save, Crashed, PendingFile};
use sb_project::vfs::VfsPath;
use serde_json::{json, Value};

/// A save that was running when the program crashed still ends in the project. Nobody can be asked about its files.
#[test]
fn nothing_is_held_after_a_crash() {
    let folder = std::env::temp_dir().join(format!("sb-gameread-recovery-{}", std::process::id()));
    for part in ["mod", "game", "Projects"] {
        fs::create_dir_all(folder.join(part)).unwrap();
    }
    let guid = "00000000-0000-0000-0000-000000000001";
    let descriptor = json!({
        "ProjectGUID": guid, "ProjectName": "mod", "ProjectType": ProjectType::DS3.number(),
        "ProjectPath": folder.join("mod"), "DataPath": folder.join("game"),
    });
    fs::write(folder.join(format!("Projects/{guid}.json")), descriptor.to_string()).unwrap();
    let mut registry = Registry::default();
    sb_contract::register(&mut registry);
    sb_gameread::register(&mut registry);
    sb_core::register(&mut registry);
    let host = Host::new(Shared::default(), registry);
    start_in(&host, &folder).unwrap();
    let call = |name: &str, project, args| {
        let answer = host.call(Call { name: name.to_owned(), project, args }).unwrap().into_json().unwrap();
        serde_json::from_str::<Value>(&answer).unwrap()
    };
    let task = serde_json::from_value(call("project/open", None, json!({ "guid": guid }))).unwrap();
    let id: ProjectId = serde_json::from_str(&host.shared.tasks().wait(task).unwrap().into_json().unwrap()).unwrap();

    // Compressed, with a version in its header that every game refuses
    let mut data = b"DCX\0".to_vec();
    data.resize(0x60, 0xFF);
    let path = VfsPath::new("a.dcx").unwrap();
    let cx = TaskContext::detached(&host, Some(id));
    let bytes = |path: &VfsPath| vec![PendingFile::bytes("a", Vec::new(), path.clone(), data.clone())];
    assert_eq!(save(&cx, |_| Ok(bytes(&path))).unwrap().failed.len(), 1, "it is held otherwise");
    call("game-read/drop-held", Some(id), json!(["a.dcx"]));

    let (saving, is_saving) = channel();
    let running = thread::spawn({
        let (cx, path, data) = (cx.clone(), path.clone(), data.clone());
        move || {
            let paths = vec![path.clone()];
            let file = PendingFile::new("a", Vec::new(), paths, move |files| {
                saving.send(()).unwrap();
                let end = Instant::now() + Duration::from_secs(20);
                while !is_recovering() && Instant::now() < end {
                    thread::sleep(Duration::from_millis(1));
                }
                files.write(&path, &data)
            });
            save(&cx, |_| Ok(vec![file])).unwrap()
        }
    });
    is_saving.recv().unwrap();
    let lines = recover(&host, vec![Crashed { id, name: "mod".to_owned() }]);
    assert_eq!(lines, Vec::<String>::new());
    assert_eq!(running.join().unwrap().saved, ["a"]);
    assert_eq!(fs::read(folder.join("mod/a.dcx")).unwrap(), data);
    assert_eq!(call("game-read/saves", Some(id), Value::Null)["held"], json!([]));
    fs::remove_dir_all(&folder).unwrap();
}
