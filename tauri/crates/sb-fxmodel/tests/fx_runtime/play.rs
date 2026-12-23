//! Repeats what the generator did with an effect.

use crate::snapshot::{number, Snapshot};
use crate::{hash, Effect, EFFECTS};
use sb_fx::fxr3::FxrGame;
use sb_fxmodel::fx_model::ItemId;
use sb_fxmodel::fx_runtime::*;
use sb_io::numerics::Matrix4x4;
use sb_io::Vector3;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub struct Host {
    /// Effects of this game can be started. None has no effects.
    pub game: Option<FxrGame>,
    pub external: HashMap<i32, f32>,
    pub motion: u64,
}

impl FxHost for Host {
    fn effect(&mut self, id: i32) -> Option<Arc<FxEffectDef>> {
        let effect = EFFECTS.values().find(|e| Some(e.game) == self.game && e.def.id == id)?;
        Some(Arc::clone(&effect.def))
    }

    fn external(&self, id: i32) -> f32 {
        self.external.get(&id).copied().unwrap_or(0.0)
    }

    fn motion(&self, t: f32) -> Option<Matrix4x4> {
        match self.motion {
            1 => Some(Matrix4x4::from_translation(Vector3::new(3.07 * t, 0.0, 0.0))),
            2 => {
                let position = Vector3::new(2.0 * t, t * t, (t * 3.0).sin());
                Some(Matrix4x4::from_rotation_y(t * 2.0) * Matrix4x4::from_translation(position))
            }
            _ => None,
        }
    }
}

pub struct Player {
    pub context: FxRuntimeContext,
    pub instance: FxEffectInstance,
    pub host: Host,
    nodes: Vec<ItemId>,
    hidden: HashSet<ItemId>,
    differences: Vec<String>,
}

impl Player {
    pub fn new(effect: &Effect, seed: u32) -> Self {
        let mut player = Self::of_def(Arc::clone(&effect.def), seed);
        player.host.game = Some(effect.game);
        player.nodes.clone_from(&effect.nodes);
        player
    }

    pub fn of_def(def: Arc<FxEffectDef>, seed: u32) -> Self {
        let mut context = FxRuntimeContext::default();
        Self {
            instance: FxEffectInstance::new(def, seed, &mut context),
            context,
            host: Host { game: None, external: HashMap::new(), motion: 0 },
            nodes: Vec::new(),
            hidden: HashSet::new(),
            differences: Vec::new(),
        }
    }

    pub fn step(&mut self, dt: f32) {
        self.instance.update(dt, &mut self.context, &mut self.host);
        assert_eq!(self.context.counts.nodes, self.instance.nodes().count());
        let particles: usize = self.instance.nodes().map(|node| node.particles().len()).sum();
        assert_eq!(self.context.counts.particles, particles);
    }

    /// What isn't as in the file, up to the first operation with a difference.
    pub fn play(&mut self, operations: &Value) -> Vec<String> {
        for (i, operation) in operations.as_array().unwrap().iter().enumerate() {
            self.operate(operation);
            if !self.differences.is_empty() {
                let place = format!("operation {i}, {}, at {}", operation[0], self.instance.time());
                self.differences.insert(0, place);
                break;
            }
        }
        std::mem::take(&mut self.differences)
    }

    fn operate(&mut self, operation: &Value) {
        let float = |i: usize| number(&operation[i]) as f32;
        let int = |i: usize| operation[i].as_i64().unwrap();
        let vector = |i: usize| Vector3::new(float(i), float(i + 1), float(i + 2));
        match operation[0].as_str().unwrap() {
            "step" => self.steps(int(1), float(2), operation[3].as_str().unwrap()),
            "simulate" => {
                self.instance.simulate_to(float(1), float(2), &mut self.context, &mut self.host);
                let actual = self.counts();
                self.compare(operation[3].as_str().unwrap(), &actual, 0);
            }
            "snap" => {
                let instance = &self.instance;
                let is_hidden =
                    |def: &FxEffectDef, id: ItemId| def.id == instance.def().id && self.hidden.contains(&id);
                let snapshot = Snapshot::new(instance, &self.context, &self.host, &is_hidden);
                self.differences.extend(snapshot.differences(&operation[1]));
            }
            "restart" => {
                let old = std::mem::take(&mut self.context);
                self.context.camera_position = old.camera_position;
                self.context.forces.wind = old.forces.wind;
                let def = Arc::clone(self.instance.def());
                self.instance = FxEffectInstance::new(def, int(1) as u32, &mut self.context);
            }
            "terminate" => self.instance.terminate(),
            "external" => drop(self.host.external.insert(int(1) as i32, float(2))),
            "camera" => self.context.camera_position = vector(1),
            "wind" => self.context.forces.wind = vector(1),
            "volumes" => self.context.forces.use_volumes = int(1) != 0,
            "motion" => self.host.motion = int(1) as u64,
            "world" => {
                self.instance.set_world(Matrix4x4::from_rotation_x(float(1)) * Matrix4x4::from_translation(vector(2)));
            }
            "limits" => {
                self.context.max_particles = int(1) as usize;
                self.context.max_nodes = int(2) as usize;
                self.context.max_proxy_depth = int(3) as usize;
                self.context.max_emissions_per_update = int(4) as u32;
            }
            "hide" => {
                let places = operation[1].as_array().unwrap().iter();
                self.hidden = places.map(|i| self.nodes[i.as_u64().unwrap() as usize]).collect();
            }
            other => panic!("{other}"),
        }
    }

    /// The numbers after each step, where `*3` stands for the same three times, or their hash.
    fn steps(&mut self, count: i64, dt: f32, expected: &str) {
        let mut actual: Vec<String> = Vec::new();
        for _ in 0..count {
            self.step(dt);
            actual.push(self.counts());
        }
        if expected.starts_with('#') {
            let runs = actual.chunk_by(|a, b| a == b);
            let runs = runs.map(|run| match run.len() {
                1 => run[0].clone(),
                length => format!("{}*{length}", run[0]),
            });
            let text = runs.collect::<Vec<_>>().join(" ");
            if hash(text.chars().map(u32::from)) != expected {
                self.differences.push(format!("the counts have another hash than {expected}: {text}"));
            }
            return;
        }
        let expected = expected.split(' ').flat_map(|item| {
            let (counts, times) = item.split_once('*').unwrap_or((item, "1"));
            std::iter::repeat_n(counts, times.parse().unwrap())
        });
        for (step, (expected, actual)) in expected.zip(&actual).enumerate() {
            self.compare(expected, actual, step);
        }
    }

    fn counts(&self) -> String {
        let nodes = self.instance.nodes().count();
        format!("{}/{nodes}/{}", self.context.counts.particles, self.instance.state())
    }

    fn compare(&mut self, expected: &str, actual: &str, step: usize) {
        if expected != actual && self.differences.is_empty() {
            let text = format!("step {step}: {expected} particles, nodes and state expected, but there are {actual}");
            self.differences.push(text);
        }
    }
}
