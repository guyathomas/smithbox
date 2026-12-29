//! Export copies of maps without matching ER asset placements. Preserve the
//! input compression and all non-asset parts, even when names coincide.
use super::{asset, assets::AssetList, read_json, Kind, Output, Report, Source};
use sb_containers::{compress, unwrap_dcx, DcxType};
use sb_contract::{AppError, ProjectType, Result, TaskContext};
use sb_maps::read::MapFile;
use sb_msb::er::{parts::PartData, MapFile as ErMap};
use sb_project::vfs::VfsPath;
use std::collections::HashSet;

fn remove(map: &mut ErMap, names: &HashSet<String>) -> usize {
    let parts = &mut map.parts.entries;
    let before = parts.len();
    parts.retain(|part| {
        !matches!(&part.data, PartData::Asset(_))
            || !part.model_name.as_ref().is_some_and(|n| names.contains(&n.to_ascii_lowercase()))
    });
    before - parts.len()
}

pub(super) fn maps(
    cx: &TaskContext,
    source: &Source,
    to: &Output,
    kind: Kind,
    check: &impl Fn() -> Result<()>,
) -> Result<Report> {
    if source.game != ProjectType::ER {
        return Err(AppError::unsupported("Strip asset placements is for Elden Ring."));
    }
    let name = if kind == Kind::StripTrees { "SpeedTreeAssets.json" } else { "GrassAssets.json" };
    let list: AssetList = read_json(&asset(&source.data, "MSB").join(source.target()).join(name))?;
    let names: HashSet<_> = list.entries.into_iter().map(|s| s.to_ascii_lowercase()).collect();
    if names.is_empty() {
        return Err(AppError::invalid(format!("No entries in {name}.")));
    }
    let mut written = HashSet::new();
    let maps = source.dictionary.entries.iter().filter(|e| e.msb()).collect::<Vec<_>>();
    let mut report = Report::default();
    for entry in &maps {
        report.checking(cx, &entry.path, maps.len())?;
        let mut export = || -> Result<()> {
            let path = VfsPath::new(&entry.path)?;
            if !written.insert(path.key().to_owned()) {
                return Ok(());
            }
            let Some(data) = source.files.try_read(&path)? else { return Ok(()) };
            let (raw, compression) = unwrap_dcx(&data, &source.options)?;
            let mut map = MapFile::read(source.game, &raw, &source.options)?;
            let MapFile::ER(er) = &mut map else { return Err(AppError::invalid(&entry.path)) };
            let removed = remove(er, &names);
            let bytes = if removed == 0 {
                // Preserve unchanged map bytes, including game-specific padding.
                data.to_vec()
            } else {
                let rewritten = map.to_bytes()?;
                if compression == DcxType::None {
                    rewritten
                } else {
                    compress(&rewritten, compression)?
                }
            };
            check()?;
            to.map(cx, &mut report, &path, &bytes, check)?;
            report.changed += removed;
            Ok(())
        };
        if let Err(error) = export() {
            check()?;
            report.failed(&entry.path, error);
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_msb::{er::parts::Part, Entry};
    #[test]
    fn strip_filters_asset_placements_only() {
        let mut map = ErMap::default();
        for (kind, model) in [("MapPiece", "AEG_12"), ("Asset", "AEG_12"), ("Asset", "aeg_13")] {
            let mut part = Part::new_of(Part::KINDS.iter().position(|k| k.name == kind).unwrap());
            part.model_name = Some(model.into());
            map.parts.entries.push(part);
        }
        assert_eq!(remove(&mut map, &HashSet::from(["aeg_12".to_owned()])), 1);
        assert!(matches!(map.parts.entries[0].data, PartData::MapPiece(_)));
        assert_eq!(map.parts.entries[1].model_name.as_deref(), Some("aeg_13"));
    }
}
