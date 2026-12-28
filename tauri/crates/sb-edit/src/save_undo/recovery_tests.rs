use std::sync::Arc;

use sb_contract::*;
use sb_project::vfs::{english, OpenOptions, VfsPath};

use super::super::{save, DocKey, PendingFile, Replaced, UnsavedRule};
use super::*;

/// "good" is saved, "bad" can't be.
struct TestEditor;
impl Editor for TestEditor {
    fn id(&self) -> &'static str {
        "test"
    }
    fn available(&self, _: &Descriptor) -> Availability {
        Availability::Available
    }
    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        let file = |(doc, key): (DocId, &DocKey)| UnsavedFile {
            editor: "test".to_owned(),
            name: key.name().to_owned(),
            doc: Some(doc),
        };
        project.documents().unsaved("test").map(file).collect()
    }
    fn save(&self, cx: &TaskContext, _: SaveScope) -> Result<SaveReport> {
        assert!(is_recovering());
        save(cx, |project| {
            let files = project.documents().unsaved("test").map(|(doc, key)| match key.name() {
                "bad" => PendingFile::failed("bad", vec![doc], AppError::invalid("half edited")),
                "fresh" => {
                    let path = VfsPath::new("fresh").unwrap();
                    PendingFile::new("fresh", vec![doc], vec![path.clone()], move |out| {
                        out.write_new(&path, b"first")?;
                        assert!(out.write_new(&path, b"second").is_err());
                        Ok(())
                    })
                }
                name => PendingFile::bytes(name, vec![doc], VfsPath::new(name).unwrap(), b"new".to_vec()),
            });
            Ok(files.collect())
        })
    }
}

fn open(folder: &Path, docs: &[&'static str]) -> (Arc<Host>, ProjectId) {
    fs::create_dir_all(folder).unwrap();
    fs::write(folder.join("good"), "old").unwrap();
    let mut registry = Registry::default();
    registry.editor(Arc::new(TestEditor));
    let host = Host::new(Shared::default(), registry);
    let descriptor = Descriptor { project_path: folder.display().to_string(), ..Descriptor::default() };
    let options = OpenOptions { prefer_loose: false, dictionaries: folder.join("none"), text: english() };
    let files = ProjectFiles::open(&descriptor, &options, |_, _| Ok(())).unwrap().0;
    let id = host.add_project(|project| {
        project.parts.insert(files);
        for name in docs {
            let doc = project.open_doc(DocKey::new("test", *name), UnsavedRule::Differs)?;
            project.replace(&[doc], |_| Ok(Replaced::Unsaved))?;
        }
        Ok(())
    });
    (host, id.unwrap())
}

/// One test, because only one recovery runs at a time in a program.
#[test]
fn saves_beside_the_project() {
    let root = std::env::temp_dir().join(format!("sb-edit-recovery-{}", std::process::id()));
    let run = |host: &Arc<Host>, id, running_save| {
        let projects = vec![Crashed { id, name: "My: mod".to_owned() }];
        recover_with(host, projects, &root.join("fallback"), running_save, Duration::from_millis(1500))
    };
    let folders = |path: &Path| fs::read_dir(path).map_or(Vec::new(), |all| all.map(|f| f.unwrap().path()).collect());
    let second = Duration::from_secs(1);

    let (host, id) = open(&root.join("clean"), &[]);
    assert_eq!(run(&host, id, second), Vec::<String>::new());
    assert!(!root.join("clean/.recovery").exists());

    let (host, id) = open(&root.join("a"), &["good", "fresh", "bad"]);
    fs::write(root.join("a/fresh"), "someone else's file").unwrap();
    let lines = run(&host, id, second);
    let recovered = folders(&root.join("a").join(".recovery"));
    assert_eq!(recovered.len(), 1);
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines[0].contains("My: mod") && lines[0].contains(&recovered[0].display().to_string()));
    assert!(lines[1].contains("Back up") && lines[1].contains("compare"));
    assert_eq!(lines[2], "Not recovered from test: bad");
    assert_eq!(fs::read(recovered[0].join("good")).unwrap(), b"new");
    assert_eq!(fs::read(recovered[0].join("fresh")).unwrap(), b"first");
    assert_eq!(fs::read(root.join("a/fresh")).unwrap(), b"someone else's file");
    assert!(recovered[0].join("About these files.txt").is_file());
    assert_eq!(fs::read(root.join("a/good")).unwrap(), b"old", "the project's own file");
    assert!(!is_recovering());

    // A file in the way, so the folder can't be made in the project
    let (host, id) = open(&root.join("b"), &["good"]);
    fs::write(root.join("b/.recovery"), "").unwrap();
    assert_eq!(run(&host, id, second).len(), 2);
    let recovered = folders(&root.join("fallback"));
    assert!(recovered[0].display().to_string().ends_with(" My_ mod"));
    assert_eq!(fs::read(recovered[0].join("good")).unwrap(), b"new");

    #[cfg(unix)]
    {
        let (host, id) = open(&root.join("linked"), &["good"]);
        let other = root.join("elsewhere");
        fs::create_dir_all(&other).unwrap();
        std::os::unix::fs::symlink(&other, root.join("linked/.recovery")).unwrap();
        assert_eq!(run(&host, id, second).len(), 2);
        assert!(folders(&other).is_empty());
        assert_eq!(folders(&root.join("fallback")).len(), 2);
    }

    for replace in [false, true] {
        let project = root.join(format!("move-{replace}"));
        let (host, id) = open(&project, &["good"]);
        fs::rename(&project, root.join(format!("away-{replace}"))).unwrap();
        if replace {
            fs::create_dir(&project).unwrap();
        }
        let before = folders(&root.join("fallback"));
        let lines = run(&host, id, second);
        assert_eq!(lines.len(), 2, "{lines:?}");
        let after = folders(&root.join("fallback"));
        assert_eq!(after.len(), before.len() + 1);
        let recovered = after.iter().find(|dir| !before.contains(dir)).unwrap();
        assert_eq!(fs::read(recovered.join("good")).unwrap(), b"new");
        assert_eq!(project.exists(), replace);
        assert!(folders(&project).is_empty());
    }

    // A save that hangs, with the file that is recovered
    let (host, id) = open(&root.join("c"), &["good"]);
    let hanging = TaskContext::detached(&host, Some(id));
    let (send, receive) = mpsc::channel::<()>();
    let (begin, begun) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        save(&hanging, |_| {
            Ok(vec![PendingFile::new("slow", vec![], vec![VfsPath::new("good").unwrap()], move |_| {
                begin.send(()).unwrap();
                let _ = receive.recv();
                Ok(())
            })])
        })
    });
    begun.recv().unwrap();
    assert_eq!(run(&host, id, Duration::from_millis(50)).len(), 2);
    assert_eq!(folders(&root.join("c").join(".recovery")).len(), 1);
    drop(send);
    thread.join().unwrap().unwrap();

    // The crashed thread still holds the project
    let (host, id) = open(&root.join("d"), &["good"]);
    struct Alive {
        _until_drop: mpsc::Sender<()>,
    }
    impl Part for Alive {}
    let (alive, finished) = mpsc::channel::<()>();
    let lines = host
        .edit_project(id, |project| {
            project.parts.insert(Alive { _until_drop: alive });
            Ok(run(&host, id, Duration::ZERO))
        })
        .unwrap();
    assert_eq!(lines, ["The unsaved changes of \"My: mod\" couldn't be recovered: it took too long"]);
    // The remaining owner of the project is the worker blocked on that
    // lock. Wait for it to exit before checking that it didn't write.
    drop(host);
    assert_eq!(finished.recv_timeout(second), Err(mpsc::RecvTimeoutError::Disconnected));
    assert!(!root.join("d/.recovery").exists());

    fs::remove_dir_all(&root).unwrap();
}
