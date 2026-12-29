//! Effect metadata shared by Time Act and LuaTimeAct. The order of
//! parameters matters when metadata names no Particles field.
use super::{floor::Floors, Event};
use crate::tae_data::{SimulationRole as Role, TimeActDef};
use sb_project::project_model::AliasType;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Effect {
    pub id: i32,
    pub dummy: i32,
    pub one_shot: bool,
    pub ignore_angle: bool,
    pub follows: bool,
    pub start: f32,
    pub end: Option<f32>,
    pub seed: u32,
}

fn effect_id(event: &Event, tagged: Option<&str>, floors: &Floors, material: i32) -> Option<i32> {
    let name = tagged.or_else(|| event.parameters.contains_key("FFXID").then_some("FFXID")).or_else(|| {
        event
            .parameters
            .keys()
            .find(|name| {
                let name = name.to_ascii_lowercase();
                name.starts_with("ffxid") && !name.contains("deprecated")
            })
            .map(String::as_str)
    })?;
    let id = event.integer(name)?;
    if event.simulation.role == Role::FloorEffect {
        floors.resolve(id, material)
    } else {
        (id > 0).then_some(id)
    }
}

pub fn cue(event: &Event, index: usize, def: &TimeActDef, floors: &Floors, material: i32) -> Option<Effect> {
    if matches!(event.simulation.role, Role::Bullet | Role::Attack | Role::Throw | Role::CastMagic) {
        return None;
    }
    let template = def.event(event.kind)?;
    let name = template.name.to_ascii_lowercase();
    let alias = def.alias_parameter(event.kind, AliasType::Particles);
    if alias.is_none() && !name.contains("ffx") {
        return None;
    }
    let id = effect_id(event, alias, floors, material)?;
    let one_shot = name.contains("oneshot");
    let start = event.start;
    let end = (!one_shot && event.end != f32::MAX).then(|| event.end.max(start + 1. / 30.));
    let dummy = event.integer("DummyPolyID").or_else(|| event.integer("DummyPolyBladeBaseID")).unwrap_or(-1);
    let seed = (id as u32).wrapping_mul(0x9e37_79b1) ^ (index as u32).rotate_left(13) ^ start.to_bits();
    Some(Effect {
        id,
        dummy,
        start,
        end,
        one_shot,
        ignore_angle: event.integer("IsIgnoreDummyPolyAngle").is_some_and(|n| n != 0),
        follows: event.integer("IsFollowDummyPoly") != Some(0),
        seed: seed | 1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tae_data::Simulation;
    use sb_scripts::tae::ParamValue;

    #[test]
    fn particle_alias_precedes_exact_name_then_first_non_deprecated() {
        let mut event = Event {
            uid: 1,
            kind: 100,
            start: 0.,
            end: 1.,
            state: None,
            simulation: Simulation { role: Role::None, animation_base: 0, animation_step: 1 },
            parameters: Default::default(),
        };
        let floors = Floors::default();
        let read = |e: &Event, tag| effect_id(e, tag, &floors, 1);
        for (key, id) in [("FFXIDDeprecated", 1), ("fFxIdA", 2), ("FFXIDOther", 3)] {
            event.parameters.insert(key.to_owned(), ParamValue::S32(id));
        }
        assert_eq!(read(&event, None), Some(2));
        event.parameters.insert("FFXID".into(), ParamValue::S32(4));
        assert_eq!(read(&event, None), Some(4));
        assert_eq!(read(&event, Some("FFXIDOther")), Some(3));
        event.parameters.insert("FFXIDOther".into(), ParamValue::S32(0));
        assert_eq!(read(&event, Some("FFXIDOther")), None);
        assert_eq!(read(&event, Some("missing")), None);
    }
}
