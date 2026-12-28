//! Validate game files, even when the current project overrides them.
//! Compare uncompressed bytes, so only differences in the serializer count.
use super::{params, report::Report};
use sb_assets::Btl;
use sb_containers::{unwrap_dcx, ReadOptions};
use sb_contract::{AppError, ProjectType, Result, TaskContext};
use sb_io::SoulsFile;
use sb_maps::read::MapFile;
use sb_nav::nva::Nva;
use sb_project::{
    project_model::{containers_game, read_options, FileEntry, FileKind, ProjectModel},
    vfs::{VfsPath, WriteOptions},
};
use sb_scripts::gparam::Gparam;
use sb_settings::Settings;
use serde::Deserialize;
use std::collections::HashSet;
use ts_rs::TS;

#[derive(Deserialize, TS)]
#[ts(rename = "DeveloperValidation")]
pub(super) struct Validation {
    pub kind: Kind,
    pub copies: bool,
}

#[derive(Deserialize, TS, Clone, Copy, PartialEq, Eq)]
#[ts(rename = "DeveloperValidator")]
pub(super) enum Kind {
    Msb,
    Btl,
    Nva,
    Gparam,
    Definitions,
    SelectedPadding,
    AllPadding,
}

impl Kind {
    fn roundtrip(self, game: ProjectType, raw: &[u8], options: &ReadOptions) -> Result<Vec<u8>> {
        fn write<T: SoulsFile>(raw: &[u8], options: &ReadOptions) -> Result<Vec<u8>> {
            Ok(T::from_bytes_with(raw, options.ignore_asserts)?.to_bytes()?)
        }
        match self {
            Self::Msb => MapFile::read(game, raw, options)?.to_bytes(),
            Self::Btl => write::<Btl>(raw, options),
            Self::Nva => write::<Nva>(raw, options),
            Self::Gparam => write::<Gparam>(raw, options),
            _ => Err(AppError::invalid("Not a file validator.")),
        }
    }
}

fn output_name(file: &FileEntry, kind: Kind, seen: &mut HashSet<String>) -> String {
    let name = file.path.file_name();
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let name = if kind == Kind::Gparam { format!("{stem}.gparam") } else { stem.to_owned() };
    if seen.insert(name.to_lowercase()) {
        return name;
    }
    // Several maps can contain a file with the same name. Give each pair its own folder.
    let parent = file.path.parent();
    let mut suffix = usize::from(parent.relative().is_empty());
    loop {
        let prefix = if suffix == 0 { String::new() } else { format!("{suffix}/") };
        let path = if parent.relative().is_empty() {
            format!("{prefix}{name}")
        } else {
            format!("{prefix}{}/{}", parent.relative(), name)
        };
        if seen.insert(path.to_lowercase()) {
            return path;
        }
        suffix += 1;
    }
}

pub(super) fn run(cx: TaskContext, args: Validation) -> Result<Report> {
    super::enabled(cx.shared())?;
    let (kind, format) = match args.kind {
        Kind::Msb => (FileKind::Maps, "msb"),
        Kind::Btl => (FileKind::Lights, "btl"),
        Kind::Nva => (FileKind::Navmeshes, "nva"),
        Kind::Gparam => (FileKind::Gparams, "gparam"),
        Kind::Definitions => return params::validate(&cx),
        Kind::SelectedPadding | Kind::AllPadding => return params::padding(&cx, args.kind == Kind::AllPadding),
    };
    let model = cx.read(|p| Ok(p.parts.get::<ProjectModel>()?.clone()))?;
    let game = model.descriptor.project_type;
    let options = read_options(containers_game(game)?, &cx.shared().get::<Settings>());
    let files = model.locator.list(kind);
    let root = VfsPath::new(&format!("/.tests/{format}-mismatches"))?;
    let mut report = Report::default();
    let mut outputs = HashSet::new();
    let mut wrote_files = false;
    for file in files {
        let name = file.path.as_str();
        report.checking(&cx, name, files.len())?;
        let mut check = || -> Result<()> {
            let Some(stored) = model.files.vanilla().try_read(&file.path)? else {
                // The project may have added a file without a vanilla source.
                return Ok(());
            };
            let (raw, _) = unwrap_dcx(&stored, &options)?;
            let written = args.kind.roundtrip(game, &raw, &options)?;
            report.compare(&file.name, &raw, &written);
            if args.copies {
                let name = output_name(file, args.kind, &mut outputs);
                let a = root.join(&format!("decompressed/{name}"))?;
                let b = root.join(&format!("mismatches/{name}"))?;
                cx.check()?;
                super::enabled(cx.shared())?;
                model.files.write_pair((&a, &raw), (&b, &written), &WriteOptions { prev: false, backup: false })?;
                wrote_files = true;
            }
            Ok(())
        };
        if let Err(error) = check() {
            cx.check()?;
            report.failed(name, error);
        }
    }
    if wrote_files {
        report.outputs.push(root.relative().to_owned());
    }
    cx.check()?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_validator_runs_the_real_serializer_and_rejects_corrupt_input() {
        let game = ProjectType::ER;
        for (kind, raw) in [
            (Kind::Msb, MapFile::new(game).unwrap().to_bytes().unwrap()),
            (Kind::Btl, Btl::default().to_bytes().unwrap()),
            (Kind::Gparam, Gparam::default().to_bytes().unwrap()),
            (Kind::Nva, Nva::default().to_bytes().unwrap()),
        ] {
            let options = ReadOptions::default();
            assert_eq!(kind.roundtrip(game, &raw, &options).unwrap(), raw);
            assert!(kind.roundtrip(game, &raw[..3], &options).is_err());
        }
    }
    #[test]
    fn a_change_without_a_length_change_is_also_a_mismatch() {
        let mut report = Report::default();
        report.compare("same", b"ab", b"ab");
        report.compare("different", b"ab", b"ac");
        report.compare("shorter", b"ab", b"a");
        assert_eq!(report.changed, 2);
        assert_eq!(report.issues[0].bytes, Some((2, 2)));
        assert_eq!(report.issues[1].bytes, Some((2, 1)));
    }
}
