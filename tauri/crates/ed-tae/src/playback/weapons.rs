//! Resolve weapon absorption tables once per appearance or parameter revision.
//! Both hands can use the same model. Index by the equipment slot's mesh
//! source so a left-hand change can't move the other instance.

use super::{Events, Frame};
use crate::tae_data::SimulationRole as Role;
use ed_preview::animation::Drive;
use ed_preview::composition::{Appearance, Attachment, Characters, Hand, WeaponLocation as Location};
use std::collections::HashMap;

struct Weapon {
    source: usize,
    left: bool,
    invisible: Option<i32>,
    placements: HashMap<Location, Attachment>,
}

fn location(events: &Events, frame: &Frame, left: bool, invisible: Option<i32>) -> Location {
    use Location::*;
    let default = match (frame.style, left) {
        (2, true) => LeftBoth,
        (2, false) => RightHang,
        (3, false) => RightBoth,
        (3, true) => LeftHang,
        (_, true) => Left,
        _ => Right,
    };
    let mut place = default;
    let enabled = match frame.style {
        2 => "IsEnabledWhile2HandingLeftWeapon",
        3 => "IsEnabledWhile2HandingRightWeapon",
        _ => "IsEnabledWhile1Handing",
    };
    let (change, condition) = if left {
        ("LHModel0ChangeType", "LHModel0AbsorpPosParamCondition")
    } else {
        ("RHModel0ChangeType", "RHModel0AbsorpPosParamCondition")
    };
    for id in &frame.locations {
        let Some(ev) = events.0.iter().find(|e| e.uid == *id) else { continue };
        if ev.float(enabled) == Some(0.) || ev.float(condition).is_some_and(|v| Some(v as i32) != invisible) {
            continue;
        }
        let Some(value) = ev.float(change) else { continue };
        place = match value as i32 {
            -1 => default,
            0 => Left,
            1 => Right,
            2 if left => LeftBoth,
            2 => RightBoth,
            3 if left => LeftHang,
            3 => RightHang,
            _ => place,
        };
    }
    place
}

#[derive(Default)]
pub struct Placements {
    weapons: Vec<Weapon>,
    dummies: HashMap<i32, Attachment>,
}

impl Placements {
    /// Call after preparing the character body on a worker.
    pub fn of(characters: &Characters, appearance: &Appearance, events: &Events) -> Self {
        let mut weapons = vec![];
        for (source, part) in appearance.parts.iter().enumerate() {
            let Some(hand) = part.hand else { continue };
            let invisible = characters.invisible_type(part);
            let placements =
                Location::ALL.into_iter().filter_map(|to| Some((to, characters.placement(part, to)?))).collect();
            weapons.push(Weapon { source, left: hand == Hand::Left, invisible, placements });
        }
        let mut dummies = HashMap::new();
        if !weapons.is_empty() {
            for event in events.0.iter().filter(|e| e.simulation.role == Role::WeaponDummyLocation) {
                let Some(value) = event.float("Model0DummyPolyID").filter(|id| *id >= 0.) else { continue };
                let id = value as i32;
                if let Some(placement) = characters.placement_at_dummy(id) {
                    dummies.insert(id, placement);
                }
            }
        }
        Self { weapons, dummies }
    }

    pub fn apply(&self, events: &Events, frame: &Frame, drive: &mut Drive) {
        for weapon in &self.weapons {
            let attached = if let Some(dummy) = frame.dummies[usize::from(weapon.left)] {
                self.dummies.get(&dummy)
            } else {
                let location = location(events, frame, weapon.left, weapon.invisible);
                weapon.placements.get(&location)
            };
            if !drive.attachment_at(weapon.source, attached) {
                drive.attachment_at(weapon.source, None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playback::Event;
    use crate::tae_data::Simulation;
    use sb_scripts::tae::{ParamValue, Parameters};

    #[test]
    fn two_hand_grips_respect_event_condition_and_last_override() {
        let events = Events::default();
        let mut frame = Frame::new(3);
        assert_eq!(location(&events, &frame, true, Some(0)), Location::LeftHang);
        assert_eq!(location(&events, &frame, false, Some(0)), Location::RightBoth);
        let change = |uid, place, enabled| {
            let mut parameters = Parameters::default();
            parameters.insert("RHModel0ChangeType".into(), ParamValue::F32(place));
            parameters.insert("RHModel0AbsorpPosParamCondition".into(), ParamValue::F32(5.));
            parameters.insert("IsEnabledWhile2HandingRightWeapon".into(), ParamValue::B(enabled));
            let simulation = Simulation { role: Role::WeaponLocation, animation_base: 0, animation_step: 1 };
            Event { uid, kind: 0, start: 0., end: f32::MAX, simulation, parameters, state: None }
        };
        let events = Events(vec![change(2, 0., true), change(3, 1., false), change(4, -1., true)]);
        frame.locations = vec![2, 3];
        assert_eq!(location(&events, &frame, false, Some(5)), Location::Left);
        assert_eq!(location(&events, &frame, true, Some(5)), Location::LeftHang);
        assert_eq!(location(&events, &frame, false, Some(1)), Location::RightBoth);
        frame.locations.push(4);
        assert_eq!(location(&events, &frame, false, Some(5)), Location::RightBoth);
    }
}
