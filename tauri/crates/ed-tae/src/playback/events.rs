//! Decode the template and simulation metadata once per animation revision.
//! Event order is the order of the animation, including events without a
//! layout. Changing the order can change what plays.

use crate::tae_data::{Animation, Simulation, SimulationRole as Role, TimeActDef};
use sb_scripts::tae::{ParamValue, Parameters};
use std::collections::{BTreeSet, HashSet};

#[derive(Debug, Clone)]
pub struct Event {
    pub uid: u32,
    pub kind: i32,
    pub start: f32,
    /// f32::MAX for an open-ended event. An actual end time of 100 s can be finite.
    pub end: f32,
    pub simulation: Simulation,
    pub parameters: Parameters,
    pub state: Option<i32>,
}

impl Event {
    pub fn float(&self, key: &str) -> Option<f32> {
        let value = match self.parameters.get(key)? {
            ParamValue::B(on) => f32::from(*on),
            value => crate::tae_edit::numbers::to_number(value)? as f32,
        };
        value.is_finite().then_some(value)
    }

    /// Keep large unsigned IDs intact until checking for Int32 overflow.
    pub fn integer(&self, key: &str) -> Option<i32> {
        let value = match self.parameters.get(key)? {
            ParamValue::B(on) => return Some(i32::from(*on)),
            value => crate::tae_edit::numbers::to_number(value)?.round_ties_even(),
        };
        (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&value).then_some(value as i32)
    }

    pub fn active(&self, time: f32) -> bool {
        self.start <= time && time < self.end
    }

    pub fn enabled(&self, disabled: &HashSet<i32>) -> bool {
        self.state.is_none_or(|id| !disabled.contains(&id))
    }

    pub fn progress(&self, time: f32, duration: f32) -> Option<f32> {
        let length = self.end.min(duration.max(self.start)) - self.start;
        (length > 0.).then(|| ((time - self.start) / length).clamp(0., 1.))
    }
}

#[derive(Debug, Default, Clone)]
pub struct Events(pub Vec<Event>);

impl Events {
    pub fn read(animation: &Animation, def: Option<&TimeActDef>, big_endian: bool) -> Self {
        Self(
            animation
                .events
                .iter()
                .map(|item| {
                    let data = &item.data;
                    let parameters =
                        def.and_then(|d| d.parameters(data, big_endian)).map(|(_, v)| v).unwrap_or_default();
                    let simulation = def
                        .map_or(Simulation { role: Role::None, animation_base: 0, animation_step: 1 }, |d| {
                            d.simulation(data.event_type)
                        });
                    let mut event = Event {
                        uid: item.uid,
                        kind: data.event_type,
                        start: data.start_time,
                        end: data.stored_end_time(),
                        simulation,
                        parameters,
                        state: None,
                    };
                    event.state = event.integer("StateInfo").filter(|&state| state > 0);
                    event
                })
                .collect(),
        )
    }

    pub fn states(&self) -> BTreeSet<i32> {
        self.0.iter().filter_map(|event| event.state).collect()
    }

    /// Infinite events contribute only their start time to the clock.
    pub fn duration(&self) -> f32 {
        if self.0.is_empty() {
            return 1.;
        }
        self.0.iter().map(|event| if event.end == f32::MAX { event.start } else { event.end }).fold(1. / 30., f32::max)
    }

    pub fn blend_duration(&self) -> f32 {
        self.0
            .iter()
            .find(|event| event.simulation.role == Role::Blend && event.end != f32::MAX)
            .map_or(0., |event| (event.end - event.start).max(0.))
    }
}
