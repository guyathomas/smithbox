use super::{
    archive::CreateRelease,
    scan::scan,
    settings::{ConfigureRelease, ReleaseInfo, ReleaseSettings},
};
use sb_contract::{assert_bindings, AppError, Descriptor, ErrorCode, ProjectType, Result};
use sb_project::vfs::{english, OpenOptions, ProjectFiles};
use serde_json::{json, Value};
use std::{
    cell::Cell,
    fs::{self, File},
    io::Read,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};
use zip::ZipArchive;

#[test]
fn bindings() {
    assert_bindings("ed-project/release", super::register);
}

#[test]
fn a_closed_project_uses_only_its_registered_folder_and_rechecks_the_row() -> Result<()> {
    use super::{Projects, ReleaseProject};
    use sb_contract::{Host, Registry, Shared, TaskContext};
    use std::sync::Arc;

    let first = Sandbox::new();
    let second = Sandbox::new();
    first.put("only-first.txt");
    second.put("only-second.txt");
    let host = Host::new(Shared::default(), Registry::default());
    let cx = TaskContext::detached(&host, None);
    let descriptor = |guid: &str, files: &ProjectFiles| {
        Arc::new(Descriptor {
            project_type: ProjectType::DS3,
            project_guid: guid.to_owned(),
            project_name: "Twin".to_owned(),
            project_path: files.root().display().to_string(),
            ..Descriptor::default()
        })
    };
    host.shared.update::<Projects, _>(|projects| {
        projects.list = vec![descriptor("a", &first.files), descriptor("b", &second.files)];
    });
    let mut selected = ReleaseProject {
        guid: "b".to_owned(),
        name: "Twin".to_owned(),
        project_path: first.files.root().display().to_string(),
        open: None,
    };
    assert!(matches!(selected.files(&cx, false), Err(e) if e.code == ErrorCode::Conflict));
    selected.project_path = second.files.root().display().to_string();
    let files = selected.files(&cx, true)?;
    let list = scan(files.root(), &[], || selected.check(&cx))?;
    assert_eq!(list.included.len(), 1);
    assert_eq!(list.included[0].relative_path, "only-second.txt");
    host.shared.update::<Projects, _>(|projects| projects.loading = Some("b".to_owned()));
    assert_eq!(selected.check(&cx).unwrap_err().code, ErrorCode::Conflict);
    host.shared.update::<Projects, _>(|projects| {
        projects.loading = None;
        projects.list.pop();
    });
    assert_eq!(selected.check(&cx).unwrap_err().code, ErrorCode::NotFound);
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_saved_release_selection_stays_with_the_reviewed_project_folder() -> Result<()> {
    use super::{folder_version, Projects, ReleaseProject, ReviewedProject};
    use sb_contract::{Host, Registry, Shared, TaskContext};
    use std::{os::unix::fs::symlink, sync::Arc};

    let first = Sandbox::new();
    let second = Sandbox::new();
    let link = first.folder.join("Current");
    symlink(first.files.root(), &link)?;
    let host = Host::new(Shared::default(), Registry::default());
    let cx = TaskContext::detached(&host, None);
    let row = Arc::new(Descriptor {
        project_type: ProjectType::DS3,
        project_guid: "current".into(),
        project_name: "Same".into(),
        project_path: link.display().to_string(),
        ..Default::default()
    });
    host.shared.update::<Projects, _>(|projects| projects.list.push(row.clone()));
    let project = ReleaseProject {
        guid: row.project_guid.clone(),
        name: row.project_name.clone(),
        project_path: row.project_path.clone(),
        open: None,
    };
    let files = project.files(&cx, false)?;
    let review = ReviewedProject { folder_version: folder_version(&files)?, project };
    first.put("a-new-file.txt");
    review.check(&cx, &files)?;
    fs::rename(&link, first.folder.join("Previous"))?;
    symlink(second.files.root(), &link)?;
    assert!(matches!(review.files(&cx, true), Err(e) if e.code == ErrorCode::Conflict));
    let change = ConfigureRelease {
        before: ReleaseSettings::default(),
        after: ReleaseSettings { archive_name: "A".into(), ..Default::default() },
    };
    let error = change.save(&files, &row.project_name, || review.check(&cx, &files)).unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    for folder in [first.files.root(), second.files.root()] {
        assert!(!folder.join(".smithbox/Project/Release.json").exists());
    }
    Ok(())
}

struct Sandbox {
    folder: PathBuf,
    files: ProjectFiles,
}

impl Sandbox {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let folder =
            std::env::temp_dir().join(format!("project-release-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed)));
        fs::create_dir(&folder).unwrap();
        let project = folder.join("Project");
        fs::create_dir(&project).unwrap();
        let descriptor = Descriptor {
            project_type: ProjectType::Undefined,
            project_path: project.display().to_string(),
            ..Descriptor::default()
        };
        let options = OpenOptions { prefer_loose: false, dictionaries: PathBuf::new(), text: english() };
        let files = ProjectFiles::open(&descriptor, &options, |_, _| Ok(())).unwrap().0;
        Self { folder, files }
    }

    fn put(&self, name: &str) {
        let path = self.files.root().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, name).unwrap();
    }

    fn request(&self) -> CreateRelease {
        let settings = ReleaseSettings::load(&self.files).unwrap();
        let preview = scan(self.files.root(), &settings.exclude_patterns, || Ok(())).unwrap();
        let plan = settings.plan(self.files.root(), "Testing").unwrap();
        CreateRelease {
            plan_version: plan.version,
            scan_version: preview.version,
            allow_inside: false,
            overwrite: false,
        }
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn project_release_matches_csharp_scan_reasons_counts_and_zip_members() -> Result<()> {
    let csharp: Value = serde_json::from_str(include_str!("../../tests/fixtures/release/scan.json"))?;
    let project = Sandbox::new();
    let root = project.files.root();
    for path in csharp["Paths"].as_array().unwrap() {
        project.put(path.as_str().unwrap());
    }
    let settings = ReleaseSettings {
        archive_name: "  One.ZIP  ".into(),
        root_folder: r" /./pack\..\data/// ".into(),
        exclude_patterns: serde_json::from_value(csharp["Patterns"].clone())?,
        ..Default::default()
    };
    let actual = scan(root, &settings.exclude_patterns, || Ok(()))?;
    let entries: Vec<_> = actual.included.iter().chain(&actual.excluded).map(|e| json!({
        "RelativePath":e.relative_path, "FileCount":e.file_count, "Size":e.size, "Reason":e.reason, "Pattern":e.pattern
    })).collect();
    assert_eq!(json!(entries), csharp["Entries"]);
    assert_eq!(actual.included_size, csharp["IncludedSize"]);
    assert_eq!(actual.excluded_size, csharp["ExcludedSize"]);
    assert_eq!(actual.excluded_file_count, csharp["ExcludedFileCount"]);
    assert_eq!(settings.file_name("Testing"), csharp["Name"]);
    assert_eq!(settings.prefix(), csharp["Root"]);

    // Replace the dummy hidden fixture with actual C# settings before loading them through the VFS.
    let file = root.join(".smithbox/Project/Release.json");
    fs::write(&file, serde_json::to_vec(&settings)?)?;
    let (plan, count) = project.request().build(&project.files, "Testing", || Ok(()), |_, _| Ok(()))?;
    assert_eq!(count, actual.included.len());
    assert_eq!(plan.bytes, fs::metadata(&plan.target)?.len());
    assert_ne!(plan.bytes, actual.included_size);
    assert_eq!(PathBuf::from(&plan.target), project.folder.join("One.zip"));
    let mut zip = ZipArchive::new(File::open(&plan.target)?).unwrap();
    assert_eq!(zip.len(), actual.included.len());
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).unwrap();
        assert_eq!(entry.name().unwrap().as_ref(), csharp["Zip"][i].as_str().unwrap());
        let mut content = String::new();
        entry.read_to_string(&mut content)?;
        assert_eq!(content, actual.included[i].relative_path);
    }
    Ok(())
}

#[test]
fn a_settings_edit_preserves_unknown_fields_and_leaves_invalid_json_alone() -> Result<()> {
    let project = Sandbox::new();
    let path = project.files.root().join(".smithbox/Project/Release.json");
    fs::create_dir_all(path.parent().unwrap())?;
    let extra = json!({ "method":"keep", "flags":[true,42] });
    fs::write(&path, serde_json::to_vec(&json!({ "ArchiveName":"Original", "NewerEditor":extra }))?)?;
    let before = ReleaseSettings::load(&project.files)?;
    assert_eq!(before.archive_name, "Original");
    let after = ReleaseSettings { root_folder: "Mods".into(), ..before.clone() };
    ConfigureRelease { before, after: after.clone() }.save(&project.files, "Testing", || Ok(()))?;
    let saved: Value = serde_json::from_slice(&fs::read(&path)?)?;
    assert_eq!(saved["NewerEditor"], extra);
    assert_eq!(saved["ArchiveName"], "Original");
    assert_eq!(saved["RootFolder"], "Mods");
    fs::write(&path, b"{")?;
    assert!(ConfigureRelease { before: after, after: ReleaseSettings::default() }
        .save(&project.files, "Testing", || Ok(()))
        .is_err());
    assert_eq!(fs::read(&path)?, b"{");
    Ok(())
}

#[test]
fn an_invalid_saved_output_can_be_repaired_without_losing_other_fields() -> Result<()> {
    let sandbox = Sandbox::new();
    let files = &sandbox.files;
    sandbox.put("ordinary.txt");
    let path = ".smithbox/Project/Release.json";
    sandbox.put(path);
    let saved = json!({"OutputFolder":files.root().join("ordinary.txt"), "ArchiveName":"My release"});
    fs::write(files.root().join(path), saved.to_string())?;
    let ReleaseInfo::Unavailable { settings: before, error } = ReleaseInfo::load(files, "Example")? else {
        panic!("a regular file is not a folder");
    };
    assert_eq!(error.code, ErrorCode::Invalid);
    assert_eq!(before.archive_name, "My release");
    let after = ReleaseSettings { output_folder: String::new(), ..before.clone() };
    ConfigureRelease { before, after }.save(files, "Example", || Ok(()))?;
    let ReleaseInfo::Ready(plan) = ReleaseInfo::load(files, "Example")? else {
        panic!("the default destination should be usable");
    };
    assert_eq!(PathBuf::from(plan.target), sandbox.folder.join("My release.zip"));
    Ok(())
}

#[test]
fn logged_sizes_match_the_release_panel() {
    let bytes = [0, 1023, 1024, 1536, 1_310_720, 4 << 30];
    assert_eq!(bytes.map(super::archive_size), ["0 B", "1023 B", "1 KB", "1.5 KB", "1.25 MB", "4 GB"]);
}

#[test]
fn settings_recheck_foreign_keys_after_the_write_hook() -> Result<()> {
    let project = Sandbox::new();
    let folder = project.files.root().join(".smithbox/Project");
    fs::create_dir_all(&folder)?;
    let file = folder.join("Release.json");
    fs::write(&file, b"{}")?;
    let other = file.clone();
    project.files.before_write(move |_| {
        fs::write(&other, br#"{"NewKey":123}"#)?;
        Ok(())
    });
    let request = ConfigureRelease {
        before: ReleaseSettings::default(),
        after: ReleaseSettings { archive_name: "new".into(), ..ReleaseSettings::default() },
    };
    let error = request.save(&project.files, "Test", || Ok(())).unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    assert_eq!(fs::read_to_string(&file)?, r#"{"NewKey":123}"#);
    Ok(())
}

#[cfg(unix)]
#[test]
fn settings_reject_a_redirected_folder_after_the_write_hook() -> Result<()> {
    let project = Sandbox::new();
    let folder = project.files.root().join(".smithbox/Project");
    fs::create_dir_all(&folder)?;
    let outside = project.folder.join("outside");
    fs::create_dir(&outside)?;
    let link = outside.clone();
    project.files.before_write(move |_| {
        fs::rename(&folder, folder.with_extension("old"))?;
        std::os::unix::fs::symlink(&link, &folder)?;
        Ok(())
    });
    let request = ConfigureRelease {
        before: ReleaseSettings::default(),
        after: ReleaseSettings { archive_name: "new".into(), ..ReleaseSettings::default() },
    };
    assert!(request.save(&project.files, "Test", || Ok(())).is_err());
    assert_eq!(fs::read_dir(&outside)?.count(), 0);
    Ok(())
}

#[test]
fn save_settings_and_require_confirmation_for_an_internal_target_and_replacement() -> Result<()> {
    let project = Sandbox::new();
    project.put("file.dat");
    let root = project.files.root();
    let configure = || ConfigureRelease {
        before: ReleaseSettings::default(),
        after: ReleaseSettings {
            output_folder: root.join("new/output").display().to_string(),
            archive_name: "  test  ".into(),
            root_folder: "a/.././b".into(),
            exclude_patterns: vec!["  ".into(), "  # comment  ".into(), "  *.old  ".into()],
        },
    };
    let plan = configure().save(&project.files, "Testing", || Ok(()))?;
    assert!(plan.inside);
    assert!(!plan.exists);
    assert_eq!(plan.prefix, "a/b");
    assert_eq!(plan.settings, ReleaseSettings::load(&project.files)?);
    assert_eq!(plan.settings.exclude_patterns, ["# comment", "*.old"]);
    let settings: Value = serde_json::from_slice(&fs::read(root.join(".smithbox/Project/Release.json"))?)?;
    assert_eq!(settings["ArchiveName"], "test");
    assert_eq!(settings["ExcludePatterns"], json!(["# comment", "*.old"]));
    assert_eq!(configure().save(&project.files, "Testing", || Ok(())).unwrap_err().code, ErrorCode::Conflict);
    let mut args = project.request();
    let run = |args: &CreateRelease| args.build(&project.files, "Testing", || Ok(()), |_, _| Ok(()));
    assert!(run(&args).is_err());
    assert!(!root.join("new").exists());
    args.allow_inside = true;
    let (saved, _) = run(&args)?;
    assert!(saved.exists);
    assert!(run(&args).is_err());
    args.plan_version = saved.version;
    assert!(run(&args).is_err());
    args.overwrite = true;
    run(&args)?;
    Ok(())
}

#[test]
fn cancelled_or_changed_inputs_never_replace_the_previous_release() -> Result<()> {
    let project = Sandbox::new();
    let output = project.folder.join("Testing.zip");
    fs::write(&output, b"previous release")?;
    project.put("file");
    project.put("other");
    let mut args = project.request();
    args.overwrite = true;
    let cancelled = Cell::new(false);
    let run = args.build(
        &project.files,
        "Testing",
        || {
            if cancelled.get() {
                Err(AppError::cancelled())
            } else {
                Ok(())
            }
        },
        |i, _| {
            cancelled.set(i == 1);
            Ok(())
        },
    );
    assert_eq!(run.unwrap_err().code, ErrorCode::Cancelled);
    assert_eq!(fs::read(&output)?, b"previous release");
    let run = args.build(
        &project.files,
        "Testing",
        || Ok(()),
        |i, _| {
            if i == 2 {
                fs::write(project.files.root().join("file"), b"external save")?;
            }
            Ok(())
        },
    );
    assert_eq!(run.unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(fs::read(&output)?, b"previous release");
    project.put("unexpected");
    assert_eq!(args.build(&project.files, "Testing", || Ok(()), |_, _| Ok(())).unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(fs::read_dir(&project.folder)?.count(), 2);
    Ok(())
}

#[test]
fn release_requires_the_reviewed_output_folder_or_its_existing_parent() -> Result<()> {
    for suffix in ["", "new/subfolder"] {
        let project = Sandbox::new();
        project.put("mod.bin");
        let folder = project.folder.join("out");
        fs::create_dir(&folder)?;
        let output = folder.join(suffix);
        ConfigureRelease {
            before: ReleaseSettings::default(),
            after: ReleaseSettings { output_folder: output.display().to_string(), ..ReleaseSettings::default() },
        }
        .save(&project.files, "Testing", || Ok(()))?;
        let reviewed = project.request();
        fs::rename(&folder, project.folder.join("moved"))?;
        fs::create_dir(&folder)?;
        let run = |args: &CreateRelease| args.build(&project.files, "Testing", || Ok(()), |_, _| Ok(()));
        assert_eq!(run(&reviewed).unwrap_err().code, ErrorCode::Conflict);
        assert_eq!(fs::read_dir(&folder)?.count(), 0);
        run(&project.request())?;
        assert!(output.join("Testing.zip").is_file());
    }
    Ok(())
}

#[test]
fn release_rejects_replacements_even_when_size_and_modified_time_are_preserved() -> Result<()> {
    for at_destination in [false, true] {
        let project = Sandbox::new();
        let output = project.folder.join("Testing.zip");
        let input = project.files.root().join("file.txt");
        fs::write(&output, b"old")?;
        fs::write(&input, b"src")?;
        let mut args = project.request();
        args.overwrite = true;
        let path = if at_destination { &output } else { &input };
        let time = fs::metadata(path)?.modified()?;
        let replacement = project.folder.join("other");
        fs::write(&replacement, b"new")?;
        File::options().write(true).open(&replacement)?.set_modified(time)?;
        fs::rename(&replacement, path)?;
        let failure = args.build(&project.files, "Testing", || Ok(()), |_, _| Ok(())).unwrap_err();
        assert_eq!(failure.code, ErrorCode::Conflict);
        assert_eq!(fs::read(&output)?, if at_destination { b"new" } else { b"old" });
    }
    Ok(())
}

#[test]
fn release_rechecks_in_place_edits_even_if_the_last_write_time_is_restored() -> Result<()> {
    for at_destination in [false, true] {
        let project = Sandbox::new();
        let output = project.folder.join("Testing.zip");
        let input = project.files.root().join("file.txt");
        fs::write(&output, b"old")?;
        fs::write(&input, b"src")?;
        let mut args = project.request();
        args.overwrite = true;
        let path = if at_destination { &output } else { &input };
        let time = path.metadata()?.modified()?;
        // Separate the original status-change time from the subsequent edit, even on a fast tmpfs.
        std::thread::sleep(std::time::Duration::from_millis(30));
        fs::write(path, b"new")?;
        File::options().write(true).open(path)?.set_modified(time)?;
        let failure = args.build(&project.files, "Testing", || Ok(()), |_, _| Ok(())).unwrap_err();
        assert_eq!(failure.code, ErrorCode::Conflict);
        assert_eq!(fs::read(&output)?, if at_destination { b"new" } else { b"old" });
    }
    Ok(())
}

#[test]
fn names_and_empty_releases_are_checked() -> Result<()> {
    let project = Sandbox::new();
    assert!(project.request().build(&project.files, "Testing", || Ok(()), |_, _| Ok(())).is_err());
    let mut settings = ReleaseSettings::default();
    assert_eq!(settings.file_name(""), "Release.zip");
    assert_eq!(settings.file_name("Name.ZIP"), "Name.zip");
    settings.archive_name = r"C:\dir/file?*".into();
    assert_eq!(settings.file_name("unused"), "C__dir_file__.zip");
    assert!(super::scan::portable("C:/folder").is_err());
    assert!(super::scan::portable("mod/a/../data").is_err());
    assert!(super::scan::portable("mod/CON.txt").is_err());
    Ok(())
}

#[cfg(unix)]
#[test]
fn rejects_a_file_which_is_also_a_folder_on_windows() {
    let project = Sandbox::new();
    project.put("mod");
    if project.files.root().join("MOD").exists() {
        return;
    }
    project.put("MOD/stage.bin");
    let error = scan(project.files.root(), &[], || Ok(())).unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
}

#[cfg(unix)]
#[test]
fn ignores_links_in_the_source_and_checks_the_resolved_destination() -> Result<()> {
    use std::os::unix::fs::symlink;
    let project = Sandbox::new();
    let root = project.files.root();
    project.put("mod.bin");
    symlink(&project.folder, root.join("loop"))?;
    symlink(root.join("mod.bin"), root.join("link.bin"))?;
    let found = scan(root, &[], || Ok(()))?;
    assert_eq!(found.included.len(), 1);
    assert_eq!(found.excluded_file_count, 2);
    symlink(root, project.folder.join("output"))?;
    let settings = ReleaseSettings {
        output_folder: project.folder.join("output/new").display().to_string(),
        ..ReleaseSettings::default()
    };
    assert!(settings.plan(root, "Testing")?.inside);
    symlink(root.join("mod.bin"), project.folder.join("Testing.zip"))?;
    let mut args = project.request();
    args.overwrite = true;
    assert!(args.build(&project.files, "Testing", || Ok(()), |_, _| Ok(())).is_err());
    assert_eq!(fs::read(root.join("mod.bin"))?, b"mod.bin");
    Ok(())
}
