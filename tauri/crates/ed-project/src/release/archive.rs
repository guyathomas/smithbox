//! Stream the disk versions, never the unsaved editor buffers. Publish only after the archive is complete.
use super::scan::{self, ReleaseEntry, ReleaseScan};
use super::settings::{ReleasePlan, ReleaseSettings};
use chrono::{Datelike, Timelike};
use sb_contract::{AppError, ErrorCode, InFile, Result};
use sb_project::vfs::{ProjectFiles, VfsPath};
use sb_settings::settings::{stage_with, FileStamp};
use serde::Deserialize;
use std::{
    fs::{self, File, Metadata},
    io::{BufWriter, Read, Write},
    path::Path,
};
use ts_rs::TS;
use zip::{result::ZipError, write::SimpleFileOptions, CompressionMethod, ZipWriter};

#[derive(Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub(super) struct CreateRelease {
    pub plan_version: String,
    pub scan_version: String,
    pub allow_inside: bool,
    pub overwrite: bool,
}

fn zip_error(err: ZipError) -> AppError {
    AppError::new(ErrorCode::Io, err.to_string())
}

fn changed() -> AppError {
    AppError::conflict("The project changed since the file list was shown. Refresh the release before building it.")
}

fn verify(entry: &ReleaseEntry, path: &Path, meta: &Metadata, handle: Option<&File>) -> Result<()> {
    let revision = || match handle {
        Some(file) => FileStamp::of(file).in_file(path).map(scan::revision),
        None => scan::file_revision(path, meta),
    };
    if !meta.is_file()
        || scan::link(meta)
        || meta.len() != entry.size
        || meta.modified().ok() != entry.modified
        || revision()? != entry.revision
    {
        return Err(changed().with_details(&entry.relative_path));
    }
    Ok(())
}

fn options(entry: &ReleaseEntry) -> SimpleFileOptions {
    let mut options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .large_file(entry.size >= u32::MAX as u64)
        .unix_permissions(0o644);
    if let Some(time) = entry.modified {
        let d = chrono::DateTime::<chrono::Local>::from(time);
        if let Ok(time) = zip::DateTime::from_date_and_time(
            d.year() as u16,
            d.month() as u8,
            d.day() as u8,
            d.hour() as u8,
            d.minute() as u8,
            d.second() as u8,
        ) {
            options = options.last_modified_time(time);
        }
    }
    options
}

fn write(
    dest: &mut File,
    root: &Path,
    scan: &ReleaseScan,
    prefix: &str,
    check: &impl Fn() -> Result<()>,
    progress: &impl Fn(usize, usize) -> Result<()>,
) -> Result<()> {
    let mut zip = ZipWriter::new(BufWriter::new(dest));
    let mut buffer = vec![0; 256 * 1024];
    for (index, entry) in scan.included.iter().enumerate() {
        check()?;
        let name = &entry.relative_path;
        let path = root.join(name);
        let folder = path.parent().ok_or_else(changed)?;
        scan::check_folder(root, folder)?;
        let before = path.symlink_metadata().in_file(&path)?;
        verify(entry, &path, &before, None)?;
        let mut input = File::open(&path).in_file(&path)?;
        let opened = input.metadata().in_file(&path)?;
        verify(entry, &path, &opened, Some(&input))?;
        // Check the directory entries again before reading from the open handle.
        scan::check_folder(root, folder)?;
        verify(entry, &path, &path.symlink_metadata().in_file(&path)?, None)?;
        let member = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
        zip.start_file(member, options(entry)).map_err(zip_error)?;
        let mut bytes = 0;
        loop {
            check()?;
            let read = input.read(&mut buffer).in_file(&path)?;
            if read == 0 {
                break;
            }
            bytes += read as u64;
            if bytes > entry.size {
                return Err(changed().with_details(name));
            }
            zip.write_all(&buffer[..read])?;
        }
        if bytes != entry.size {
            return Err(changed().with_details(name));
        }
        verify(entry, &path, &input.metadata().in_file(&path)?, Some(&input))?;
        progress(index + 1, scan.included.len())?;
    }
    zip.finish().map_err(zip_error)?.flush()?;
    Ok(())
}

impl CreateRelease {
    fn verify_target(&self, plan: &ReleasePlan) -> Result<()> {
        if plan.version != self.plan_version {
            return Err(AppError::conflict("The output or settings changed. Check the release destination again."));
        }
        if plan.inside && !self.allow_inside {
            return Err(AppError::refused("Confirm the ZIP destination inside the project"));
        }
        let target = &plan.destination;
        if plan.exists {
            if !self.overwrite {
                return Err(AppError::conflict("Confirm replacement of the existing ZIP"));
            }
            let metadata = fs::symlink_metadata(target).in_file(target)?;
            if !metadata.is_file() || scan::link(&metadata) {
                return Err(AppError::refused("The output must be a regular file"));
            }
        }
        if !plan.prefix.is_empty() {
            scan::portable(&plan.prefix)?;
        }
        let file =
            target.file_name().and_then(|s| s.to_str()).ok_or_else(|| AppError::invalid("Invalid archive name"))?;
        scan::portable(file)
    }

    pub fn build(
        &self,
        files: &ProjectFiles,
        name: &str,
        check: impl Fn() -> Result<()>,
        progress: impl Fn(usize, usize) -> Result<()>,
    ) -> Result<(ReleasePlan, usize)> {
        check()?;
        let plan = ReleaseSettings::load(files)?.plan(files.root(), name)?;
        self.verify_target(&plan)?;
        let collect = || {
            let current = scan::scan(files.root(), &plan.settings.exclude_patterns, &check)?;
            if current.version != self.scan_version {
                return Err(changed());
            }
            if current.included.is_empty() {
                return Err(AppError::invalid("There are no files to release"));
            }
            Ok(current)
        };
        let current = collect()?;
        let staged =
            stage_with(&plan.destination, |out| write(out, &plan.source, &current, &plan.prefix, &check, &progress))?;
        // A save can complete while a large ZIP is being compressed. Check the entire list,
        // including files already written, before replacing any previous release.
        let paths = current.included.iter().map(|e| VfsPath::new(&e.relative_path)).collect::<Result<Vec<_>>>()?;
        let _reservation = files.try_reserve(&paths).ok_or_else(changed)?;
        check()?;
        collect()?;
        // A Windows reader can delay the final replacement. Confirm the destination
        // again on every retry in case the other program wrote a new archive.
        staged.commit_if(plan.exists && self.overwrite, || {
            check()?;
            let current = ReleaseSettings::load(files)?.plan_in(files.root(), name, Some(&plan.output_ancestor))?;
            self.verify_target(&current)
        })?;
        Ok((plan.settings.plan(files.root(), name)?, current.included.len()))
    }
}

#[cfg(all(test, unix))]
#[test]
fn retargeting_the_output_alias_does_not_redirect_cleanup() -> Result<()> {
    use sb_contract::{Descriptor, ProjectType};
    use sb_project::vfs::{english, OpenOptions};
    use std::os::unix::fs::symlink;

    let folder = std::env::temp_dir().join(format!("release-alias-{}", std::process::id()));
    fs::create_dir(&folder)?;
    let root = folder.join("project");
    let output = folder.join("output");
    let other = folder.join("other");
    let alias = folder.join("alias");
    fs::create_dir_all(root.join(".smithbox/Project"))?;
    fs::create_dir(&output)?;
    fs::create_dir(&other)?;
    symlink(&output, &alias)?;
    fs::write(root.join("mod"), b"data")?;
    fs::write(output.join("Test.zip"), b"original")?;
    let settings = ReleaseSettings { output_folder: alias.display().to_string(), ..ReleaseSettings::default() };
    fs::write(root.join(".smithbox/Project/Release.json"), serde_json::to_vec(&settings)?)?;
    let descriptor = Descriptor {
        project_path: root.display().to_string(),
        project_type: ProjectType::Undefined,
        ..Descriptor::default()
    };
    let options = OpenOptions { prefer_loose: false, dictionaries: Default::default(), text: english() };
    let files = ProjectFiles::open(&descriptor, &options, |_, _| Ok(()))?.0;
    let request = CreateRelease {
        plan_version: settings.plan(&root, "Test")?.version,
        scan_version: scan::scan(&root, &[], || Ok(()))?.version,
        allow_inside: false,
        overwrite: true,
    };
    let result = request.build(
        &files,
        "Test",
        || Ok(()),
        |_, _| {
            let temporary = fs::read_dir(&output)?
                .filter_map(|entry| entry.ok())
                .find(|entry| entry.path().extension().is_some_and(|ext| ext == "tmp"))
                .expect("a ZIP is being staged");
            fs::write(other.join(temporary.file_name()), b"unrelated")?;
            fs::rename(&alias, folder.join("former-alias"))?;
            symlink(&other, &alias)?;
            Ok(())
        },
    );
    assert_eq!(result.unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(fs::read(output.join("Test.zip"))?, b"original");
    assert_eq!(fs::read_dir(&output)?.count(), 1);
    assert_eq!(fs::read_dir(&other)?.count(), 1);
    assert_eq!(fs::read(fs::read_dir(&other)?.next().unwrap()?.path())?, b"unrelated");
    fs::remove_dir_all(folder)?;
    Ok(())
}
