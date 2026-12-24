use std::collections::{BTreeSet, HashMap, HashSet};

use sb_contract::Result;
use sb_maps::read::maps;
use sb_msb::er::parts::{Part, PartData};
use sb_project::project_model::ProjectModel;
use sb_settings::localization::Argument;

use super::check::{Check, ProblemKind, Severity};
use crate::havok_banks::{HavokFiles, Layer};
use crate::placement_rules::connects::{
    can_be_active, connects, is_open_world, target_name, LOAD_LEVELS, MAX_FOREIGN_AREAS, MAX_TARGETS, WORLD_STATES,
};
use crate::placement_rules::map_numbers;
use crate::session::{EntityKind, FileKind};

/// The connect collisions of Elden Ring. The game copies their targets into a list without looking whether they fit, and
/// stops with too many other areas. The rest are connects that do nothing.
pub(super) fn check_connects(check: &mut Check) -> Result<()> {
    let map = check.map;
    if connects(map).next().is_none() {
        return Ok(());
    }
    let mut collisions = HashMap::new();
    for (_, entity) in map.of_kind(EntityKind::Part) {
        let Some(part) = entity.data().downcast_ref::<Part>() else { continue };
        if matches!(part.data, PartData::Collision(_)) {
            collisions.entry(part.name.as_str()).or_insert(part);
        }
    }
    let known: HashSet<_> =
        maps(check.project.parts.get::<ProjectModel>()?).into_iter().map(|map| map.name.to_ascii_lowercase()).collect();
    // `None` while the collision of the map isn't loaded. A connect needs a high one
    let files = check.project.parts.get::<HavokFiles>().ok();
    let files = files.filter(|files| {
        files.of(map.id(), FileKind::Collision).any(|file| Layer::of(file.name()) == Some(Layer::High))
    });
    let has_file = files.map(|files| {
        |model: &str| {
            let name =
                format!("h{}_{}.hkx.dcx", map.name().get(1..).unwrap_or_default(), model.get(1..).unwrap_or_default());
            files.find(map.id(), FileKind::Collision, &name).is_some()
        }
    });
    let own_area = map_numbers(map.name()).map(|[area, ..]| area);
    let (mut targets, mut areas) = (HashSet::new(), BTreeSet::new());
    let (mut one_too_many, mut area_too_many) = (None, None);

    for (object, part, connect) in connects(map) {
        let words = check.words;
        let mut warn = |key: &str, values: &[&dyn Argument]| {
            check.add(object, ProblemKind::ConnectCollision, Severity::Warning, words.format(key, values));
        };
        let area = connect.map_id[0];
        // Without an area the game skips it
        if let Some(target) = target_name(connect.map_id).filter(|target| !target.eq_ignore_ascii_case(map.name())) {
            if targets.insert(target.clone()) && targets.len() > MAX_TARGETS {
                one_too_many.get_or_insert(object);
            }
            if Some(area) != own_area && areas.insert(area) && areas.len() > MAX_FOREIGN_AREAS {
                area_too_many.get_or_insert(object);
            }
            if !known.is_empty() && !known.contains(&target) {
                warn("MAP_SaveCheck_Issue_Connect_Missing_Target", &[&target]);
            }
        }
        let model = part.model_name.as_deref().unwrap_or_default();
        if let Some(has_file) = &has_file {
            if model.chars().count() > 1 && !has_file(model) {
                let binder = format!("h{}", map.name().get(1..).unwrap_or_default());
                warn("MAP_SaveCheck_Issue_Connect_No_Collision_File", &[&model, &binder]);
            }
        }
        match connect.collision_name.as_deref().filter(|name| !name.is_empty()) {
            None => warn("MAP_SaveCheck_Issue_Connect_No_Collision", &[]),
            Some(name) => {
                let of = collisions.get(name).map(|collision| collision.model_name.as_deref().unwrap_or_default());
                if let Some(of) = of.filter(|of| !of.eq_ignore_ascii_case(model)) {
                    warn("MAP_SaveCheck_Issue_Connect_Model_Mismatch", &[&model, &name, &of]);
                }
            }
        }
        let level = connect.unk_t08;
        if is_open_world(area) && !LOAD_LEVELS.contains(&level) {
            warn("MAP_SaveCheck_Issue_Connect_Load_Level", &[&level]);
        }
        let state = connect.unk_t0a;
        if !WORLD_STATES.contains(&state) {
            warn("MAP_SaveCheck_Issue_Connect_World_State", &[&state]);
        } else if !can_be_active(connect) {
            warn("MAP_SaveCheck_Issue_Connect_Never_Active", &[&state]);
        }
    }

    if let Some(object) = one_too_many {
        let message =
            check.words.format("MAP_SaveCheck_Issue_Connect_Too_Many_Targets", &[&targets.len(), &MAX_TARGETS]);
        check.add(object, ProblemKind::ConnectCollision, Severity::Error, message);
    }
    if let Some(object) = area_too_many {
        let names = areas.iter().map(|area| format!("m{area:02}")).collect::<Vec<_>>().join(", ");
        let message = check
            .words
            .format("MAP_SaveCheck_Issue_Connect_Too_Many_Areas", &[&areas.len(), &MAX_FOREIGN_AREAS, &names]);
        check.add(object, ProblemKind::ConnectCollision, Severity::Error, message);
    }
    Ok(())
}
