//! Explicit output folders for developer exports. Names from game files can
//! never select a path outside the folder the user picked.
use super::report::Report;
use sb_contract::{AppError, InFile, Result, TaskContext};
use sb_settings::settings::{stage_file, stage_with, StagedFile};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
};
use ts_rs::TS;

#[derive(Deserialize, TS)]
#[ts(rename = "DeveloperOutput")]
pub(super) struct Destination {
    pub folder: String,
    pub overwrite: bool,
}

pub(super) struct Output {
    root: PathBuf,
    overwrite: bool,
}

pub(super) fn existing(folder: &str) -> Result<PathBuf> {
    let path = Path::new(folder);
    if !path.is_absolute() || !path.is_dir() {
        return Err(AppError::invalid(format!("Select an existing directory. {folder}")));
    }
    path.canonicalize().in_file(path)
}

impl Output {
    pub fn new(cx: &TaskContext, destination: &Destination) -> Result<Self> {
        let root = existing(&destination.folder)?;
        super::kit::check_location(cx.shared(), &root, false)?;
        Ok(Self { root, overwrite: destination.overwrite })
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn path(&self, name: &str) -> Result<PathBuf> {
        let mut parts = Path::new(name).components();
        if !matches!(parts.next(), Some(Component::Normal(_)))
            || parts.next().is_some()
            || name.contains(['/', '\\', ':', '\0'])
        {
            return Err(AppError::invalid(format!("Invalid export file name {name:?}")));
        }
        let target = self.root.join(name);
        if !self.overwrite && target.try_exists().in_file(&target)? {
            return Err(AppError::conflict(format!("{} already exists", target.display())));
        }
        Ok(target)
    }
    pub fn publish(&self, cx: &TaskContext, report: &mut Report, file: StagedFile, path: &Path) -> Result<()> {
        cx.check()?;
        super::enabled(cx.shared())?;
        // Another project can be imported while the exporter is running.
        if self.root.canonicalize().in_file(&self.root)? != self.root {
            return Err(AppError::conflict("The export folder moved."));
        }
        super::kit::check_location(cx.shared(), &self.root, false)?;
        file.commit(self.overwrite)?;
        report.outputs.push(path.display().to_string());
        Ok(())
    }
    pub fn bytes(&self, cx: &TaskContext, report: &mut Report, name: &str, data: &[u8]) -> Result<()> {
        let path = self.path(name)?;
        self.publish(cx, report, stage_file(&path, data)?, &path)
    }
    /// Preserve the MSB's relative path without descending through links
    /// that could redirect a map copy into the source game's folder.
    pub fn map(
        &self,
        cx: &TaskContext,
        report: &mut Report,
        path: &sb_project::vfs::VfsPath,
        data: &[u8],
        check: &impl Fn() -> Result<()>,
    ) -> Result<()> {
        let mut root = self.root.clone();
        for part in path.parent().parts() {
            root.push(part);
            if !root.try_exists().in_file(&root)? {
                fs::create_dir(&root).in_file(&root)?;
            }
            let kind = fs::symlink_metadata(&root).in_file(&root)?.file_type();
            if kind.is_symlink() || !kind.is_dir() || !root.canonicalize().in_file(&root)?.starts_with(&self.root) {
                return Err(AppError::invalid(format!("Invalid map export folder {}", root.display())));
            }
        }
        let to = Self { root, overwrite: self.overwrite };
        let path = to.path(path.file_name())?;
        let staged = stage_file(&path, data)?;
        check()?;
        to.publish(cx, report, staged, &path)
    }
    pub fn json<T: Serialize + ?Sized>(
        &self,
        cx: &TaskContext,
        report: &mut Report,
        name: &str,
        value: &T,
    ) -> Result<()> {
        self.json_checked(cx, report, name, value, &|| Ok(()))
    }
    pub fn json_checked<T: Serialize + ?Sized>(
        &self,
        cx: &TaskContext,
        report: &mut Report,
        name: &str,
        value: &T,
        check: &impl Fn() -> Result<()>,
    ) -> Result<()> {
        let path = self.path(name)?;
        let file = stage_with(&path, |to| {
            let mut writer = std::io::BufWriter::new(to);
            serde_json::to_writer_pretty(&mut writer, value)?;
            writer.flush().in_file(&path)
        })?;
        check()?;
        self.publish(cx, report, file, &path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cannot_escape_a_chosen_folder() {
        let output = Output { root: PathBuf::from("exports"), overwrite: true };
        for bad in ["", "..", ".", "../special.xml", "a/file.json", r"bad\file.json", r"C:\game.bin", "x:meta"] {
            assert!(output.path(bad).is_err(), "{bad}");
        }
        assert!(output.path("ER_MaterialDefinitions.json").unwrap().ends_with("ER_MaterialDefinitions.json"));
    }

    #[test]
    fn a_project_registered_during_an_export_protects_the_original_bytes() {
        use sb_contract::{Descriptor, Host, Registry, Shared};
        use sb_core::app_host::Projects;
        use sb_settings::Settings;
        use std::sync::Arc;

        let host = Host::new(Shared::default(), Registry::default());
        host.shared.update::<Settings, _>(|s| s.developer.Developer_Enable_Tools = true);
        let cx = TaskContext::detached(&host, None);
        let dir = std::env::temp_dir().join(format!("sb-dev-protect-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let destination = Destination { folder: dir.display().to_string(), overwrite: true };
        let out = Output::new(&cx, &destination).unwrap();
        let path = out.path("layout_export.txt").unwrap();
        fs::write(&path, b"original").unwrap();
        let staged = stage_file(&path, b"new").unwrap();
        host.shared.update::<Projects, _>(|projects| {
            projects.list.push(Arc::new(Descriptor { data_path: destination.folder, ..Default::default() }));
        });
        let mut report = Report::default();
        assert!(out.publish(&cx, &mut report, staged, &path).is_err());
        assert!(report.outputs.is_empty());
        assert_eq!(fs::read(&path).unwrap(), b"original");
        fs::remove_dir_all(dir).unwrap();
    }
}
