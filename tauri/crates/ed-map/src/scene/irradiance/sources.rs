use std::any::Any;
use std::collections::BTreeMap;
use std::sync::Arc;

use sb_contract::ProjectType;
use sb_fields::Value;
use sb_io::Matrix4x4;
use sb_mapfiles::btpb::Group;
use sb_msb::Shape;
use sb_render::scene_pipeline::LightingProfile;

use super::super::groups::field;
use super::super::snapshot::Object;
use crate::session::{EntityData, EntityKind, FileKind, OpenMap};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Region {
    pub id: i32,
    pub world: Matrix4x4,
    pub priority: i32,
    pub fade: f32,
    pub diffuse: f32,
    pub specular: f32,
}

#[derive(PartialEq)]
pub(in crate::scene) struct Sources {
    pub name: String,
    pub(super) regions: Vec<Region>,
    pub(super) grids: Vec<(Matrix4x4, Arc<Group>)>,
}

/// The ER/NR game check runs before the property lookup. A ten-code-unit name
/// can still supply a numeric ID from its last three UTF-16 code units.
fn link(game: ProjectType, name: &str, property: i32, fixed: i32, enabled: bool) -> Option<i32> {
    if game == ProjectType::AC6 {
        let id = if fixed >= 0 { fixed } else { property };
        return (enabled && id >= 0).then_some(id);
    }
    let name: [u16; 10] = name.encode_utf16().collect::<Vec<_>>().try_into().ok()?;
    if property >= 0 {
        return Some(property);
    }
    let digit = |i: usize| i32::from(name[i]) - i32::from(b'0');
    let id = digit(7) * 100 + digit(8) * 10 + digit(9);
    (0..=i16::MAX as i32).contains(&id).then_some(id)
}

fn region(game: ProjectType, map: &OpenMap, id: u32, world: Matrix4x4) -> Option<Region> {
    let entry = map.entity(id).ok()?.entry()?;
    if !matches!(entry.shape()?, Shape::Box { .. }) {
        return None;
    }
    region_values(game, &map.name_of(id), map.fields(id)?, world)
}

fn region_values(game: ProjectType, name: &str, fields: &dyn sb_fields::Object, world: Matrix4x4) -> Option<Region> {
    let int = |name| i32::try_from(field(fields, name)?.as_integer()?).ok();
    let float = |name, otherwise| match field(fields, name) {
        Some(Value::F32(v)) => v,
        _ => otherwise,
    };
    let number = int("EnvMapNumber")?;
    let ac6 = game == ProjectType::AC6;
    if ac6 && int("UseIrradianceVolume").is_none() {
        return None;
    }
    let link = link(game, name, number, int("FixedEnvMapNumber").unwrap_or(-1), int("UseIrradianceVolume") != Some(0))?;
    Some(Region {
        id: link,
        world,
        priority: int("Priority").unwrap_or(0),
        fade: float(if ac6 { "TransitionDist" } else { "FadeDistance" }, 0.),
        diffuse: float("AmbientDiffuseIntensity", 1.),
        specular: float("AmbientSpecularIntensity", 1.),
    })
}

impl Sources {
    pub fn for_preview(
        game: ProjectType,
        name: &str,
        file: &sb_maps::read::MapFile,
        probes: Vec<Group>,
    ) -> Option<Arc<Self>> {
        let mut sources = Self { name: name.to_owned(), regions: vec![], grids: vec![] };
        if matches!(game, ProjectType::ER | ProjectType::NR | ProjectType::AC6) {
            sources.regions = sb_maps::read::entries(file.regions())
                .filter_map(|entry| {
                    let Shape::Box { width, depth, height } = *entry.shape()? else { return None };
                    let mut transform = crate::entities::own_transform(entry);
                    transform.scale = sb_io::Vector3::new(width, height, depth);
                    region_values(game, entry.name(), entry, transform.matrix())
                })
                .collect();
        } else if LightingProfile::of(game).has_light_probes {
            sources.grids = probes.into_iter().map(|group| (Matrix4x4::IDENTITY, Arc::new(group))).collect()
        }
        (!sources.regions.is_empty() || !sources.grids.is_empty()).then(|| Arc::new(sources))
    }

    pub fn of(game: ProjectType, map: &OpenMap, items: &BTreeMap<u32, Arc<Object>>) -> Option<Arc<Self>> {
        let mut sources = Self { name: map.name().to_string(), regions: vec![], grids: vec![] };
        if matches!(game, ProjectType::ER | ProjectType::NR | ProjectType::AC6) {
            sources.regions = map
                .of_kind(EntityKind::Region)
                .filter_map(|(id, _)| region(game, map, id, items.get(&id)?.world))
                .collect();
        } else if LightingProfile::of(game).has_light_probes {
            let parent = map
                .files()
                .iter()
                .filter(|f| f.kind == FileKind::BTPB)
                .filter_map(|f| f.node)
                .min_by_key(|&id| !map.name_of(id).ends_with("_0000"))?;
            for (id, entity) in map.of_kind(EntityKind::LightProbeVolume).filter(|(_, e)| e.parent() == Some(parent)) {
                let EntityData::Object(group) = entity.data() else {
                    continue;
                };
                let Some(item) = items.get(&id) else {
                    continue;
                };
                let shared: Arc<dyn Any + Send + Sync> = group.clone();
                if let Ok(group) = shared.downcast::<Group>() {
                    sources.grids.push((item.world, group));
                }
            }
        }
        (!sources.regions.is_empty() || !sources.grids.is_empty()).then(|| Arc::new(sources))
    }
}

#[test]
fn region_ids_respect_shape_name_gate_and_fixed_override() {
    use ProjectType::*;
    assert_eq!(link(ER, "short", 17, -1, true), None);
    assert_eq!(link(NR, "1234567041", -1, -1, true), Some(41));
    assert_eq!(link(ER, "1234567041", 9, -1, true), Some(9));
    assert_eq!(link(AC6, "short", 17, 9, true), Some(9));
    assert_eq!(link(AC6, "short", 17, 9, false), None);
}
