use super::*;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("smithbox-publish-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn output(&self) -> Output {
        self.named("out")
    }

    fn named(&self, name: &str) -> Output {
        let folders = Folders { roots: Vec::new(), files: BTreeMap::new(), ignored: Vec::new(), scanned: 0 };
        Output::new(text(&self.0.join(name)).unwrap(), &folders, false).unwrap()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn write(output: &mut Output, relative: &str) -> Result<()> {
    output.write(relative, |sink| sink.write_all(b"ours").in_file(relative))
}

fn publish(output: Output) -> Result<String> {
    output.verify(|| Ok(()))?.commit(&[])
}

#[test]
fn publishes_into_a_new_or_previously_empty_folder() {
    for exists in [false, true] {
        let root = Scratch::new();
        let path = root.0.join("out");
        if exists {
            fs::create_dir(&path).unwrap();
        }
        let mut output = root.output();
        write(&mut output, "event/a").unwrap();
        write(&mut output, "event/b").unwrap();
        let stage = output.staging.clone();
        publish(output).unwrap();
        assert_eq!(fs::read(path.join("event/a")).unwrap(), b"ours");
        assert_eq!(fs::read(path.join("event/b")).unwrap(), b"ours");
        assert!(!stage.exists());
    }
}

#[test]
fn a_same_length_in_place_edit_with_restored_time_is_not_published_or_removed() {
    let root = Scratch::new();
    let mut output = root.output();
    write(&mut output, "a").unwrap();
    let path = output.staging.join("a");
    let before = path.metadata().unwrap().modified().unwrap();
    fs::write(&path, b"edit").unwrap();
    File::options().write(true).open(&path).unwrap().set_modified(before).unwrap();
    assert!(publish(output).is_err());
    assert_eq!(fs::read(path).unwrap(), b"edit");
    assert!(!root.0.join("out").exists());
}

#[test]
fn a_replacement_with_the_same_bytes_is_not_ours() {
    let root = Scratch::new();
    let mut output = root.output();
    write(&mut output, "entry").unwrap();
    let path = output.staging.join("entry");
    fs::rename(&path, root.0.join("previous")).unwrap();
    fs::write(&path, b"ours").unwrap();
    assert!(publish(output).is_err());
    assert_eq!(fs::read(path).unwrap(), b"ours");
}

#[test]
fn source_rechecks_cannot_hide_a_late_edit_or_an_added_file() {
    for addition in [false, true] {
        let root = Scratch::new();
        let mut output = root.output();
        write(&mut output, "event/a").unwrap();
        let path = output.staging.join(if addition { "event/other" } else { "event/a" });
        let ready = output.verify(|| Ok(())).unwrap();
        if addition {
            fs::write(&path, b"edit").unwrap();
        } else {
            let before = path.metadata().unwrap().modified().unwrap();
            fs::write(&path, b"edit").unwrap();
            File::options().write(true).open(&path).unwrap().set_modified(before).unwrap();
        }
        assert!(ready.commit(&[]).is_err());
        assert_eq!(fs::read(path).unwrap(), b"edit");
        assert!(!root.0.join("out").exists());
    }
}

#[test]
fn the_final_inventory_refuses_a_missing_file() {
    let root = Scratch::new();
    let mut output = root.output();
    write(&mut output, "event/a").unwrap();
    write(&mut output, "event/b").unwrap();
    let path = output.staging.join("event/a");
    let kept = root.0.join("kept");
    let ready = output.verify(|| Ok(())).unwrap();
    ready.recheck_contents().unwrap();
    // An early file can disappear while the rest of a large mod is being rechecked.
    fs::rename(path, &kept).unwrap();
    assert!(ready.publish(&[]).is_err());
    assert_eq!(fs::read(kept).unwrap(), b"ours");
    assert!(!root.0.join("out").exists());
}

#[test]
fn the_final_inventory_refuses_same_name_edits_and_replacements() {
    for replaced in [false, true] {
        let root = Scratch::new();
        let mut output = root.output();
        write(&mut output, "event/a").unwrap();
        let path = output.staging.join("event/a");
        let ready = output.verify(|| Ok(())).unwrap();
        ready.recheck_contents().unwrap();
        let bytes: &[u8] = if replaced {
            fs::rename(&path, root.0.join("kept")).unwrap();
            b"ours"
        } else {
            b"edited"
        };
        fs::write(&path, bytes).unwrap();
        assert!(ready.publish(&[]).is_err());
        assert_eq!(fs::read(path).unwrap(), bytes);
        assert!(!root.0.join("out").exists());
    }
}

#[test]
fn a_folder_replaced_after_the_walk_is_not_published_or_cleaned() {
    let root = Scratch::new();
    let mut output = root.output();
    write(&mut output, "event/a").unwrap();
    let dir = output.staging.join("event");
    let kept = root.0.join("kept");
    let ready = output.verify(|| Ok(())).unwrap();
    let directories = ready.inventory().unwrap();
    fs::rename(&dir, &kept).unwrap();
    fs::create_dir(&dir).unwrap();
    fs::rename(kept.join("a"), dir.join("a")).unwrap();
    assert!(ready.confirm(directories).is_err());
    drop(ready);
    assert_eq!(fs::read(dir.join("a")).unwrap(), b"ours");
}

#[cfg(unix)]
#[test]
fn a_late_addition_changes_a_folder_already_walked() {
    let root = Scratch::new();
    let mut output = root.output();
    write(&mut output, "event/a").unwrap();
    let dir = output.staging.join("event");
    // Stay clear of coarse clocks. Backdating can also move the folder's
    // creation time on macOS, invalidating its identity before the walk.
    let future = SystemTime::now() + std::time::Duration::from_secs(86_400);
    File::open(&dir).unwrap().set_modified(future).unwrap();
    let ready = output.verify(|| Ok(())).unwrap();
    let directories = ready.inventory().unwrap();
    fs::write(dir.join("added"), b"new").unwrap();
    assert!(ready.confirm(directories).is_err());
    drop(ready);
    assert_eq!(fs::read(dir.join("added")).unwrap(), b"new");
    assert!(!dir.join("a").exists());
}

#[test]
fn replacing_the_stage_or_a_subfolder_preserves_even_the_original_file_inside_it() {
    for sub in ["", "event"] {
        let root = Scratch::new();
        let mut output = root.output();
        write(&mut output, "event/a").unwrap();
        let stage = output.staging.clone();
        let dir = if sub.is_empty() { stage.clone() } else { stage.join(sub) };
        let ready = output.verify(|| Ok(())).unwrap();
        let moved = root.0.join("moved");
        fs::rename(&dir, &moved).unwrap();
        fs::create_dir(&dir).unwrap();
        let name = if sub.is_empty() { "event" } else { "a" };
        fs::rename(moved.join(name), dir.join(name)).unwrap();
        assert!(ready.commit(&[]).is_err());
        assert_eq!(fs::read(stage.join("event/a")).unwrap(), b"ours");
        assert!(!root.0.join("out").exists());
    }
}

#[test]
fn an_empty_folder_arriving_during_a_build_is_not_the_target() {
    for exists in [false, true] {
        let root = Scratch::new();
        let path = root.0.join("out");
        if exists {
            fs::create_dir(&path).unwrap();
        }
        let mut output = root.output();
        write(&mut output, "entry").unwrap();
        if exists {
            fs::rename(&path, root.0.join("original")).unwrap();
        }
        fs::create_dir(&path).unwrap();
        let identity = directory(&path).unwrap();
        assert!(publish(output).is_err());
        assert_eq!(directory(&path).unwrap(), identity);
        assert!(fs::read_dir(path).unwrap().next().is_none());
    }
}

#[test]
fn the_original_stage_moved_into_a_replaced_parent_is_left_untouched() {
    let root = Scratch::new();
    let mut output = root.named("parent/out");
    write(&mut output, "event/a").unwrap();
    let stage = output.staging.clone();
    let parent = root.0.join("parent");
    let moved = root.0.join("moved");
    let ready = output.verify(|| Ok(())).unwrap();
    fs::rename(&parent, &moved).unwrap();
    fs::create_dir(&parent).unwrap();
    fs::rename(moved.join(stage.file_name().unwrap()), &stage).unwrap();
    assert!(ready.commit(&[]).is_err());
    assert_eq!(fs::read(stage.join("event/a")).unwrap(), b"ours");
    assert!(!parent.join("out").exists());
}

#[test]
fn cancelled_verification_leaves_an_added_file_and_removes_only_our_work() {
    let root = Scratch::new();
    let mut output = root.output();
    write(&mut output, "event/a").unwrap();
    let stage = output.staging.clone();
    let result = output.verify(|| {
        fs::write(stage.join("event/other"), b"external").unwrap();
        Err(AppError::cancelled())
    });
    assert!(result.is_err());
    assert!(!stage.join("event/a").exists());
    assert_eq!(fs::read(stage.join("event/other")).unwrap(), b"external");
}

#[test]
fn partial_writes_clean_up_only_the_original_bytes() {
    let root = Scratch::new();
    let mut output = root.output();
    let stage = output.staging.clone();
    for name in ["unchanged", "modified"] {
        let result = output.write(name, |sink| {
            sink.write_all(b"ours").unwrap();
            Err(AppError::invalid("encoding stopped"))
        });
        assert!(result.is_err());
    }
    fs::write(stage.join("modified"), b"edit").unwrap();
    drop(output);
    assert!(!stage.join("unchanged").exists());
    assert_eq!(fs::read(stage.join("modified")).unwrap(), b"edit");
}

#[cfg(unix)]
#[test]
fn replacing_the_stage_with_a_link_never_writes_to_or_cleans_an_input_folder() {
    let root = Scratch::new();
    let mut output = root.output();
    write(&mut output, "event/a").unwrap();
    let stage = output.staging.clone();
    let source = root.0.join("source");
    fs::rename(&stage, &source).unwrap();
    std::os::unix::fs::symlink(&source, &stage).unwrap();
    assert!(write(&mut output, "event/b").is_err());
    assert!(publish(output).is_err());
    assert_eq!(fs::read(source.join("event/a")).unwrap(), b"ours");
    assert!(!source.join("event/b").exists());
    assert!(stage.is_symlink());
}

#[cfg(unix)]
#[test]
fn an_output_alias_may_stay_in_place_but_cannot_be_retargeted() {
    let root = Scratch::new();
    for folder in ["kept", "other"] {
        fs::create_dir(root.0.join(folder)).unwrap();
    }
    let link = root.0.join("alias");
    std::os::unix::fs::symlink(root.0.join("kept"), &link).unwrap();
    let mut output = root.named("alias/one");
    write(&mut output, "entry").unwrap();
    publish(output).unwrap();
    assert_eq!(fs::read(root.0.join("kept/one/entry")).unwrap(), b"ours");
    let mut output = root.named("alias/two");
    write(&mut output, "entry").unwrap();
    fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink(root.0.join("other"), &link).unwrap();
    assert!(publish(output).is_err());
    assert!(!root.0.join("kept/two").exists());
    assert!(!root.0.join("other/two").exists());
}
