//! The exact game grids. A small tile is 256 metres wide, y increases to
//! the north in map names and downwards in the image.
use sb_contract::{AppError, Project, ProjectType, Result};
use sb_maps::read::maps;
use sb_project::project_model::ProjectModel;
use serde::Serialize;
use ts_rs::TS;

pub(super) fn parse(name: &str) -> Option<(u8, i32, i32, u8)> {
    if name.len() != 12 || !name.starts_with(['m', 'M']) || !name.is_ascii() {
        return None;
    }
    let pair = |s: &str| -> Option<u8> {
        (s.len() == 2 && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten()
    };
    let mut parts = name[1..].split('_');
    Some((pair(parts.next()?)?, pair(parts.next()?)? as i32, pair(parts.next()?)? as i32, pair(parts.next()?)?))
}

#[derive(Serialize, TS)]
pub(super) enum WorldGame {
    ER,
    NR,
}

pub(super) fn game(project: &Project, _: ()) -> Result<Option<WorldGame>> {
    Ok(match project.parts.get::<ProjectModel>()?.descriptor.project_type {
        ProjectType::ER => Some(WorldGame::ER),
        ProjectType::NR => Some(WorldGame::NR),
        _ => None,
    })
}

#[derive(Serialize, TS)]
pub(super) struct Block {
    name: String,
    alias: String,
    area: u8,
    variant: u8,
    level: u8,
    x: i32,
    y: i32,
    size: i32,
}

fn er_range(area: u8, k: u8, x: i32, y: i32) -> bool {
    matches!(
        (area, k, x, y),
        (60, 0, 32..=59, 30..=63)
            | (60, 1, 16..=29, 15..=31)
            | (60, 2, 8..=14, 7..=15)
            | (61, 0, 42..=57, 30..=55)
            | (61, 1, 21..=29, 17..=27)
            | (61, 2, 10..=14, 8..=13)
    )
}

fn block(nr: bool, name: String, alias: String) -> Option<Block> {
    let (area, x, y, suffix) = parse(&name)?;
    let level = suffix % 10;
    let variant = suffix / 10;
    let (rx, ry) = if nr {
        if area != 60 || level > 2 {
            return None;
        }
        (41, 40)
    } else {
        if variant > 0 || !er_range(area, level, x, y) {
            return None;
        }
        (28, 64)
    };
    let size = 256 << level;
    Some(Block { name, alias, area, variant, level, x: x * size - rx * 256, y: (ry + 1) * 256 - (y + 1) * size, size })
}

pub(super) fn blocks(project: &Project, _: ()) -> Result<Vec<Block>> {
    let model = project.parts.get::<ProjectModel>()?;
    let nr = match model.descriptor.project_type {
        ProjectType::ER => false,
        ProjectType::NR => true,
        _ => return Err(AppError::refused("World maps require Elden Ring or Nightreign")),
    };
    let mut all = maps(model).into_iter().filter_map(|m| block(nr, m.name, m.alias)).collect::<Vec<_>>();
    if !nr {
        all.sort_by_key(|b| (b.area, b.level, b.x, b.y))
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;
    #[derive(Deserialize)]
    struct Reference {
        names: Vec<String>,
        er: Vec<serde_json::Value>,
        nr: Vec<serde_json::Value>,
    }
    #[test]
    fn exact_blocks_in_both_games() {
        let records: Reference = serde_json::from_str(include_str!("../../tests/fixtures/world/layout.json")).unwrap();
        for (nr, expected) in [(false, records.er), (true, records.nr)] {
            let mut blocks = records
                .names
                .iter()
                .cloned()
                .filter_map(|s| block(nr, s, String::new()))
                .filter(|b| b.area == 60)
                .collect::<Vec<_>>();
            if !nr {
                blocks.sort_by_key(|b| (b.area, b.level, b.x, b.y))
            }
            let actual = blocks
                .iter()
                .map(|b| {
                    serde_json::json!({
                        "Name":b.name,"X":b.x,"Y":b.y,"Width":b.size,"Height":b.size,
                        "TileType":(["Small","Medium","Large"][b.level as usize])
                    })
                })
                .collect::<Vec<_>>();
            assert_eq!(actual, expected);
        }
        assert!(block(false, "m61_42_30_00".into(), String::new()).is_some());
        for name in ["m61_41_30_00", "m60_31_45_00", "m60_12_12_22", "m60_10_10_+2", "m60_01_01_01.dcx"] {
            assert!(block(false, name.into(), String::new()).is_none());
        }
    }

    #[test]
    fn all_sources_follow_the_reference_grids() {
        let cases: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/world_map/cases.json")).unwrap();
        let mut names = Vec::new();
        for area in [60, 61] {
            for last in [0, 1, 2, 3, 10, 11, 12, 52] {
                for x in (7..62).step_by(3) {
                    names.extend((6..66).step_by(5).map(|y| format!("m{area}_{x:02}_{y:02}_{last:02}")));
                }
            }
        }
        for (game, source, area) in [("er", "VanillaLayout", 60), ("er", "SoteLayout", 61), ("nr", "LimveldLayout", 60)]
        {
            let nr = game == "nr";
            let mut blocks: Vec<_> =
                names.iter().filter_map(|s| block(nr, s.clone(), String::new())).filter(|b| b.area == area).collect();
            if !nr {
                blocks.sort_by_key(|b| (b.level, b.x, b.y));
            }
            let expected = cases[game][source].as_array().unwrap();
            assert_eq!(blocks.len(), expected.len(), "{source}");
            assert!(blocks.len() >= if nr { 100 } else { 30 });
            for (b, reference) in blocks.iter().zip(expected) {
                assert_eq!(b.name, reference["name"]);
                assert_eq!(["Small", "Medium", "Large"][b.level as usize], reference["kind"]);
                assert_eq!([b.x, b.y, b.size], ["x", "y", "size"].map(|k| reference[k].as_f64().unwrap() as i32));
            }
        }
        let crater = ["m60_41_40_20", "m60_41_40_23", "m60_41_40_10"]
            .map(|name| block(true, name.into(), String::new()).is_some_and(|b| b.variant == 2));
        assert_eq!(crater, [true, false, false]);
    }
}
