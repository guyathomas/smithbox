//! EntityIdentifierTool. Return a sparse list for the UI's 9,999-row virtual list.
use super::*;
use ed_map::entities::Role;
use sb_maps::read::entity_id;
use sb_project::project_model::AliasType;
use serde::Serialize;
use std::collections::BTreeMap;
use ts_rs::TS;

const COUNT: u32 = 9999;

#[derive(Serialize, TS)]
pub(super) struct Identifiers {
    map: String,
    base: u32,
    count: u32,
    assigned: Vec<Assigned>,
}

#[derive(Serialize, TS)]
struct Assigned {
    identifier: u32,
    object: u32,
    name: String,
    alias: String,
}

fn base(game: ProjectType, map: &str) -> u32 {
    let Some([area, block, ..]) = ed_map::placement_rules::map_numbers(map) else { return 0 };
    let area = u32::from(area);
    let block = u32::from(block);
    match game {
        ProjectType::DS1 | ProjectType::DS1R | ProjectType::DS3 | ProjectType::BB | ProjectType::SDT => {
            (area * 10 + block % 10) * 10000
        }
        ProjectType::ER | ProjectType::NR | ProjectType::DB_NT | ProjectType::DB => {
            // GetBaseIdentifier builds a 12-digit string for these areas. Int32.TryParse
            // fails and returns zero. The assignment tool has a separate numbering rule.
            if matches!(area, 60 | 61) {
                0
            } else {
                (area * 100 + block) * 10000
            }
        }
        _ => 0,
    }
}

fn category(role: Role) -> Option<AliasType> {
    match role {
        Role::Enemy | Role::DummyEnemy => Some(AliasType::Characters),
        Role::Asset | Role::DummyAsset => Some(AliasType::Assets),
        Role::MapPiece => Some(AliasType::MapPieces),
        _ => None,
    }
}

pub(super) fn page(p: &Project, view: u32) -> Result<Option<Identifiers>> {
    let Some(map) = current(p, view)? else { return Ok(None) };
    let project = p.parts.get::<ProjectModel>()?;
    let first = base(project.descriptor.project_type, map.name());
    let mut assigned = BTreeMap::new();
    for (object, _, entry) in map.entries() {
        let Some(identifier) = map.fields(object).and_then(entity_id).and_then(|v| u32::try_from(v).ok()) else {
            continue;
        };
        if !(first..first + COUNT).contains(&identifier) {
            continue;
        }
        let name = entry.name();
        let key = name.split('_').next().unwrap_or_default();
        let alias = Role::of(entry)
            .and_then(category)
            .and_then(|kind| project.aliases.name(kind, key))
            .unwrap_or_default()
            .to_owned();
        // When there are duplicates the C# cache shows the last entry.
        assigned.insert(identifier, Assigned { identifier, object, name: name.into(), alias });
    }
    Ok(Some(Identifiers {
        map: map.name().into(),
        base: first,
        count: COUNT,
        assigned: assigned.into_values().collect(),
    }))
}

#[test]
fn ranges_follow_the_display_tool_including_int32_overflow() {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Example {
        game: String,
        map: String,
        base: u32,
    }
    let examples: Vec<Example> =
        serde_json::from_str(include_str!("../../tests/fixtures/browsers/identifier-ranges.json")).unwrap();
    assert_eq!(examples.len(), 4 * ProjectType::GAMES.len());
    for case in examples {
        let game = case.game.parse().unwrap();
        assert_eq!(base(game, &case.map), case.base, "{game:?} {}", case.map);
    }
    assert_eq!(base(ProjectType::ER, "bad name"), 0);
}
