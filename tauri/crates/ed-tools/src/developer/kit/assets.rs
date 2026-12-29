//! Generate the repository's model classifications, in map-piece then
//! object order. A file that is missing from the game is not an error.
use super::{Kind, Output, Report, Source};
use crate::developer::dictionary::Entry;
use sb_assets::flver::flver2::Tables;
use sb_containers::{read_file_with, unwrap_dcx, BinderFile, Bnd3, Bnd4, Bxf3, Bxf4, ReadOptions};
use sb_contract::{AppError, Result, TaskContext};
use sb_io::Reader;
use sb_project::vfs::VfsPath;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct AssetList {
    pub entries: Vec<String>,
}

fn speedtree(bytes: &[u8], options: &ReadOptions) -> Result<bool> {
    let (data, _) = unwrap_dcx(bytes, options)?;
    // IsSpeedtree is a property of the FLVER layout, independent of mesh
    // vertices. Reading the tables also avoids decoding whole mesh buffers.
    let mut reader = Reader::new(false, &data);
    reader.ignore_asserts = options.ignore_asserts;
    Ok(Tables::read(&mut reader)?.is_speedtree())
}

pub(super) fn pair(source: &Source, path: &VfsPath, header: &[u8]) -> Result<Vec<BinderFile>> {
    let name = path.as_str();
    let stem = name.strip_suffix("bhd").ok_or_else(|| AppError::invalid(name))?;
    let contents = source.files.read(&VfsPath::new(&format!("{stem}bdt"))?)?;
    let options = &source.options;
    Ok(if Bxf3::is_bhd(header, options) {
        Bxf3::read_with(header, &contents, options)?.files
    } else {
        Bxf4::read_with(header, &contents, options)?.files
    })
}

fn inspect(files: &[BinderFile], kind: Kind, options: &ReadOptions) -> Result<bool> {
    let suffix = match kind {
        Kind::SpeedTree => ".flver",
        Kind::Grass => ".grass",
        Kind::Edge => ".edge",
        _ => unreachable!(),
    };
    let Some(file) =
        files.iter().find(|f| f.name.as_deref().is_some_and(|name| name.to_ascii_lowercase().contains(suffix)))
    else {
        return Ok(false);
    };
    if kind == Kind::SpeedTree {
        speedtree(&file.bytes, options)
    } else {
        Ok(true)
    }
}

fn matches(source: &Source, entry: &Entry, kind: Kind) -> Result<bool> {
    let path = VfsPath::new(&entry.path)?;
    let Some(data) = source.files.try_read(&path)? else { return Ok(false) };
    let options = &source.options;
    if entry.extension == "flver" {
        return if kind == Kind::SpeedTree { speedtree(&data, options) } else { Ok(false) };
    }
    if entry.extension == "mapbhd" {
        return inspect(&pair(source, &path, &data)?, kind, options);
    }
    let (raw, _) = unwrap_dcx(&data, options)?;
    let files = if raw.starts_with(b"BND3") {
        read_file_with::<Bnd3>(&raw, options)?.0.files
    } else {
        read_file_with::<Bnd4>(&raw, options)?.0.files
    };
    inspect(&files, kind, options)
}

pub(super) fn list(
    cx: &TaskContext,
    source: &Source,
    to: &Output,
    kind: Kind,
    check: &impl Fn() -> Result<()>,
) -> Result<Report> {
    let all = &source.dictionary.entries;
    let order = all
        .iter()
        .filter(|e| e.piece(source.game))
        .chain(all.iter().filter(|e| e.asset(source.game)))
        .collect::<Vec<_>>();
    let mut report = Report::default();
    let mut entries = Vec::new();
    for entry in &order {
        report.checking(cx, &entry.path, order.len())?;
        match matches(source, entry, kind) {
            Ok(true) => entries.push(entry.filename.clone()),
            Ok(false) => (),
            Err(error) => report.failed(&entry.path, error),
        }
    }
    report.changed = entries.len();
    let target = match kind {
        Kind::SpeedTree => "SpeedTree",
        Kind::Grass => "Grass",
        Kind::Edge => "Edge",
        _ => unreachable!(),
    };
    let name = format!("{}_{target}Assets.json", source.target());
    check()?;
    to.json_checked(cx, &mut report, &name, &AssetList { entries }, check)?;
    Ok(report)
}
