//! Reproduce the field changes made by parity-app/Generators/MapScene.cs.
use super::{draw_groups, group_owner};
use crate::entities::{find_field, Role};
use crate::scene::backdrop::shadows;
use crate::scene::display::{EditSet, Part};
use crate::session::{EntityKind, MapSession};
use sb_contract::{Project, ProjectId, ProjectType};
use sb_fields::Value;
use sb_maps::read::MapFile;
use serde::Deserialize;
use std::fs;
use std::path::Path;

struct Dice(u64);

impl Dice {
    fn below(&mut self, count: u32) -> u32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((mixed ^ (mixed >> 31)) % u64::from(count)) as u32
    }
}

const FIELDS: [&str; 16] = [
    "DrawGroups",
    "DispGroups",
    "DisplayGroups",
    "Condition",
    "HitFilterID",
    "CollisionName",
    "CollisionPartName",
    "OverrideDirLightShadowSrc",
    "IsDirLightShadowSrc",
    "IsShadowSrc",
    "ShadowSource",
    "OverrideShadowOnly",
    "IsShadowOnly",
    "OverrideShadowDest",
    "IsShadowDest",
    "ShadowDest",
];

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    game: String,
    map: String,
    rounds: Vec<Vec<String>>,
}

fn open(case: &Case) -> Project {
    let game = ProjectType::GAMES.into_iter().find(|game| format!("{game:?}") == case.game).unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../sb-msb/tests/fixtures/{}.msb", case.map));
    let file = MapFile::read(game, &fs::read(path).unwrap(), &Default::default()).unwrap();
    let mut project = Project::new(ProjectId(1), Default::default());
    project.parts.insert(MapSession::default());
    let path = sb_project::vfs::VfsPath::new("/map/m24_01_00_00.msb.dcx").unwrap();
    let info = sb_maps::read::MapInfo { name: "m24_01_00_00".into(), alias: String::new(), path };
    MapSession::open(&mut project, info, 0, file, Default::default()).unwrap();
    project
}

fn mix(project: &mut Project, round: usize) {
    let session = project.parts.get_mut::<MapSession>().unwrap();
    let map = &session.maps()[0];
    let is_collision = |id: &u32| map.entity(*id).unwrap().role() == Some(Role::Collision);
    let objects = map.objects().to_vec();
    let collisions: Vec<String> =
        objects.iter().filter(|id| is_collision(id)).map(|id| map.name_of(*id).into_owned()).collect();
    let mut dice = Dice(round as u64);
    let mut map = session.edit(map.id()).unwrap();
    for id in &objects {
        for name in FIELDS {
            let object = map.map().fields(*id).unwrap();
            let Some(path) = find_field(object, name) else { continue };
            let value = match path.get(object).unwrap() {
                Value::Array(mut words) => {
                    let is_empty = dice.below(3) == 0;
                    for word in &mut words {
                        let new = if dice.below(4) == 0 && !is_empty { dice.below(65536) } else { 0 };
                        *word = match word {
                            Value::I32(_) => Value::I32(new as i32),
                            _ => Value::U32(new),
                        };
                    }
                    Value::Array(words)
                }
                Value::Bool(_) => Value::Bool(dice.below(2) == 1),
                Value::U8(_) => Value::U8(dice.below(if name == "HitFilterID" { 64 } else { 3 }) as u8),
                Value::I8(_) => Value::I8(dice.below(64) as i8),
                Value::I32(_) => Value::I32(dice.below(3) as i32),
                // An empty reference
                Value::String(_) | Value::Null if name.starts_with("Collision") => {
                    let index = dice.below(collisions.len() as u32 + 1) as usize;
                    Value::String(collisions.get(index).cloned().unwrap_or_default())
                }
                _ => continue,
            };
            map.set(*id, &path, value).unwrap();
        }
    }
}

#[test]
fn groups_and_shadows_are_those_of_csharp() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/scene/groups.json");
    let cases: std::collections::BTreeMap<String, Case> = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    for (name, case) in &cases {
        for (round, expected) in case.rounds.iter().enumerate() {
            let mut project = open(case);
            mix(&mut project, round);
            let map = &project.parts.get::<MapSession>().unwrap().maps()[0];
            assert_eq!(map.objects().len(), expected.len(), "{name} {round}");
            for (&id, expected) in map.objects().iter().zip(expected) {
                let context = || format!("{name} {round} {}", map.name_of(id));
                let (groups, shadow) = expected.rsplit_once(' ').unwrap();
                let actual = draw_groups(map, id).groups;
                if groups == "none" {
                    assert!(actual.is_none(), "{}", context());
                } else {
                    let mut words = groups.split(' ');
                    let owner: usize = words.next().unwrap().parse().unwrap();
                    assert_eq!(group_owner(map, id), map.objects()[owner], "{}", context());
                    let parse = |text: &str| {
                        (text != "-").then(|| {
                            text.split(',').map(|word| u32::from_str_radix(word, 16).unwrap()).collect::<Vec<_>>()
                        })
                    };
                    assert_eq!(actual, parse(words.next().unwrap()), "{}", context());
                    let part = Part::get(map, map.objects()[owner]).unwrap();
                    let [_, display] = part.pair(EditSet::Main);
                    let display = display.map(|mut field| {
                        part.collision_zero_rule(&mut field.words);
                        field.words
                    });
                    assert_eq!(display, parse(words.next().unwrap()), "{}", context());
                }
                let is_part = map.entity(id).unwrap().kind() == EntityKind::Part;
                let (casts, receives) = shadows(map.fields(id).unwrap(), is_part);
                assert_eq!(format!("{}{}", u8::from(casts), u8::from(receives)), shadow, "{}", context());
            }
        }
    }
}
