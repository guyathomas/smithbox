//! All that can be seen of a running effect, as lists of numbers.

use sb_fxmodel::fx_model::ItemId;
use sb_fxmodel::fx_runtime::*;
use sb_io::numerics::Matrix4x4;
use sb_io::{Vector2, Vector3, Vector4};
use serde_json::{json, Value};

const TOLERANCE: f64 = 1e-4;
/// A trail point holds the direction of a step that can be as short as 0.001, so the rounding of its
/// two ends is large beside it.
const TRAVEL_TOLERANCE: f64 = 1e-3;

const EYE: Vector3 = Vector3::new(1.5, 2.0, -6.0);
const FORWARD: Vector3 = Vector3::new(0.1, -0.2, 1.0);

/// JSON has no numbers for NaN and infinity.
pub fn number(value: &Value) -> f64 {
    match value.as_str() {
        Some("nan") => f64::NAN,
        Some("inf") => f64::INFINITY,
        Some("-inf") => f64::NEG_INFINITY,
        _ => value.as_f64().unwrap_or_else(|| panic!("{value}")),
    }
}

pub fn is_close(expected: f64, actual: f64, size: f64, tolerance: f64) -> bool {
    expected == actual || expected.is_nan() && actual.is_nan() || (expected - actual).abs() <= tolerance * size.max(1.0)
}

#[derive(Clone, Default)]
pub struct Row(pub Vec<f32>);

impl Row {
    pub fn add(mut self, values: &[f32]) -> Self {
        self.0.extend(values);
        self
    }

    pub fn vector(self, v: Vector3) -> Self {
        self.add(&[v.x, v.y, v.z])
    }

    fn vector2(self, v: Vector2) -> Self {
        self.add(&[v.x, v.y])
    }

    pub fn vector4(self, v: Vector4) -> Self {
        self.add(&[v.x, v.y, v.z, v.w])
    }

    fn matrix(self, m: &Matrix4x4) -> Self {
        m.rows().into_iter().fold(self, |row, line| row.vector(line.xyz()))
    }
}

/// Many rows of the same kind: the first one, and the sum of all.
#[derive(Default)]
struct Rows {
    count: u32,
    seeds: u32,
    first: Vec<f32>,
    sum: Vec<f64>,
    /// The sum without signs.
    size: Vec<f64>,
    /// How many numbers aren't in the sum: NaN, infinite and negative infinite ones, and those of large rows.
    odd: [u64; 4],
}

impl Rows {
    fn add(&mut self, seed: u32, row: Row) {
        self.count += 1;
        self.seeds ^= seed.wrapping_mul(self.count);
        if self.first.is_empty() {
            self.first.clone_from(&row.0);
            self.sum = vec![0.0; row.0.len()];
            self.size = self.sum.clone();
        }
        // Beside large numbers, small ones are what is left of others, so they can have any error
        let is_large = row.0.iter().any(|v| v.is_finite() && v.abs() >= 1e5);
        for (i, value) in row.0.into_iter().enumerate() {
            let odd = [value.is_nan(), value == f32::INFINITY, value == f32::NEG_INFINITY, is_large];
            match odd.iter().position(|&is_odd| is_odd) {
                Some(kind) => self.odd[kind] += 1,
                None => {
                    self.sum[i] += f64::from(value);
                    self.size[i] += f64::from(value.abs());
                }
            }
        }
    }

    /// Short rows are a list of the count, the seeds, the sum of all numbers and how many of them are odd.
    fn differences(&self, kind: &str, expected: &Value) -> Vec<String> {
        let expected = &match expected.as_array() {
            Some(short) => json!({ "n": short[0], "x": short[1], "total": short[2], "odd": short.get(3) }),
            None => expected.clone(),
        };
        let mut differences = Vec::new();
        let ints = |value: &Value| -> Vec<u64> {
            value.as_array().map_or(vec![0; 4], |list| list.iter().map(|v| v.as_u64().unwrap()).collect())
        };
        if expected["n"] != self.count || expected["x"] != self.seeds {
            differences.push(format!(
                "{}, seeds {} expected, but {}, {}",
                expected["n"], expected["x"], self.count, self.seeds
            ));
        } else if ints(&expected["odd"]) != self.odd {
            differences.push(format!("{} odd numbers expected, but {:?}", expected["odd"], self.odd));
        }
        let mut compare = |name: &str, actual: &[f64], sizes: &[f64]| {
            let Some(expected) = expected[name].as_array() else { return };
            assert_eq!(expected.len(), actual.len(), "{name}");
            for (i, (expected, (&actual, &size))) in expected.iter().zip(actual.iter().zip(sizes)).enumerate() {
                let expected = number(expected);
                let is_travel = kind == "trail" && (6..9).contains(&i);
                let tolerance = if is_travel { TRAVEL_TOLERANCE } else { TOLERANCE };
                if !is_close(expected, actual, size, tolerance) {
                    differences.push(format!("{name}[{i}]: {expected} expected, but {actual} (size {size})"));
                }
            }
        };
        let first: Vec<_> = self.first.iter().map(|&v| f64::from(v)).collect();
        compare("first", &first, &first.iter().map(|v| v.abs()).collect::<Vec<_>>());
        compare("sum", &self.sum, &self.size);
        if let Some(total) = expected.get("total").map(number) {
            let (actual, size) = (self.sum.iter().sum(), self.size.iter().sum());
            if !is_close(total, actual, size, TOLERANCE) {
                differences.push(format!("total {total} expected, but {actual} (size {size})"));
            }
        }
        differences
    }
}

pub struct Snapshot {
    counts: Vec<i64>,
    times: [f32; 3],
    kinds: Vec<(&'static str, Rows)>,
}

impl Snapshot {
    pub fn new(
        effect: &FxEffectInstance,
        context: &FxRuntimeContext,
        host: &dyn FxHost,
        is_hidden: &dyn Fn(&FxEffectDef, ItemId) -> bool,
    ) -> Self {
        let mut snapshot = Self { counts: Vec::new(), times: Default::default(), kinds: Vec::new() };
        for node in effect.nodes() {
            snapshot.add("node", node.seed(), node_row(node));
        }
        let mut visible = 0;
        for at in effect.visible_particles(is_hidden) {
            visible += 1;
            snapshot.add_particle(&at, host);
        }
        let mut dropped = 0;
        for node in effect.visible_nodes(is_hidden) {
            for (appearance, system) in node.gpu_systems() {
                assert!(matches!(appearance.content, FxAppearance::GpuParticles(_)));
                dropped += system.dropped();
                for p in system.particles() {
                    snapshot.add("gpu", p.seed, gpu_row(system, p, &node, host));
                }
            }
        }
        if !context.forces.is_empty() {
            for (x, y, z) in [(0.13, 0.07, -0.21), (1.11, 0.53, -0.97), (-2.03, 1.17, 2.89)] {
                snapshot.add("force", 0, Row::default().vector(context.forces.at(Vector3::new(x, y, z))));
            }
        }
        let counts = &context.counts;
        snapshot.counts = vec![
            effect.state().into(),
            effect.is_finished().into(),
            effect.nodes().count() as i64,
            effect.nodes().filter(FxNodeRef::is_dead).count() as i64,
            counts.particles as i64,
            visible,
            counts.particle_cap_hits as i64,
            counts.node_cap_hits as i64,
            counts.missing_proxies as i64,
            counts.proxy_depth_hits as i64,
            context.forces.volumes.len() as i64,
            (dropped as i32).into(),
        ];
        snapshot.times = [effect.time(), effect.state_time(), effect.terminated_time().unwrap_or(-1.0)];
        snapshot
    }

    fn add(&mut self, kind: &'static str, seed: u32, row: Row) {
        let place = self.kinds.iter().position(|(name, _)| *name == kind).unwrap_or_else(|| {
            self.kinds.push((kind, Rows::default()));
            self.kinds.len() - 1
        });
        self.kinds[place].1.add(seed, row);
    }

    fn add_particle(&mut self, at: &FxParticleOutput, host: &dyn FxHost) {
        let p = at.particle;
        let vectors = [at.position, p.position, p.direction, p.velocity, p.gravity_velocity, p.force_velocity];
        let row = vectors.into_iter().fold(Row::default(), Row::vector);
        let trail = p.trail().len() as f32;
        self.add("particle", p.seed, row.add(&[p.is_attached.into(), p.age, p.duration, p.emission_time, trail]));
        for point in p.trail() {
            let row = Row::default().vector(point.position).vector(point.axis).vector(point.travel);
            self.add("trail", point.index, row.add(&[point.time]));
        }
        for appearance in &at.node.config().unwrap().appearances {
            self.add_appearance(&appearance.content, at, host);
        }
    }

    fn add_appearance(&mut self, appearance: &FxAppearance, at: &FxParticleOutput, host: &dyn FxHost) {
        let seed = at.particle.seed;
        match appearance {
            FxAppearance::Billboard(def) => {
                if let Some(instance) = def.evaluate(at, host) {
                    self.add("billboard", seed, billboard_row(&instance));
                }
            }
            FxAppearance::Tracer(def) => {
                let mut segments = Vec::new();
                def.segments(at, EYE, host, &mut segments);
                segments.iter().for_each(|s| self.add("tracer", seed, segment_row(s)));
            }
            FxAppearance::Line(def) => {
                if let Some(segment) = def.evaluate(at, EYE, host) {
                    self.add("line", seed, segment_row(&segment));
                }
            }
            FxAppearance::Model(def) => {
                if let Some(model) = def.evaluate(at, EYE, FORWARD, host) {
                    let row = Row::default().matrix(&model.world).vector4(model.color).vector2(model.uv_offset);
                    let blend_mode = def.blend_mode_at(at, host) as f32;
                    let row = row.add(&[model.frame, blend_mode, def.animation_time(at.particle, 1.5)]);
                    self.add("model", seed, row);
                }
            }
            FxAppearance::Light(def) => {
                if let Some(light) = def.evaluate(at, host) {
                    let row = Row::default().vector(light.position).vector(light.color);
                    let row = row.add(&[light.intensity, light.range, light.spot.is_some().into()]);
                    let row = match light.spot {
                        Some(spot) => row.vector(spot.direction).add(&[spot.degrees]),
                        None => row.add(&[0.0; 4]),
                    };
                    self.add("light", seed, row);
                }
            }
            FxAppearance::LensFlare(def) => {
                for (layer, i) in
                    (0..5).flat_map(|layer| (0..=FxLensFlareDef::MAX_COUNT as usize).map(move |i| (layer, i)))
                {
                    if let Some(flare) = def.evaluate(at, layer, i, host) {
                        self.add("flare", seed, flare_row(&flare));
                    }
                }
            }
            FxAppearance::LightShaft(def) => {
                for flare in (0..def.layers as usize).filter_map(|layer| def.evaluate(at, layer, host)) {
                    self.add("shaft", seed, flare_row(&flare));
                }
            }
            FxAppearance::None | FxAppearance::Force(_) | FxAppearance::GpuParticles(_) => {}
        }
    }

    pub fn differences(&self, expected: &Value) -> Vec<String> {
        let mut differences = Vec::new();
        let counts: Vec<_> = expected["counts"].as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect();
        if counts != self.counts {
            differences.push(format!("counts {counts:?} expected, but {:?}", self.counts));
        }
        for (expected, actual) in expected["times"].as_array().into_iter().flatten().zip(self.times) {
            if !is_close(number(expected), actual.into(), 1.0, 1e-5) {
                differences.push(format!("times {} expected, but {:?}", expected, self.times));
            }
        }
        let names: Vec<_> = expected.as_object().unwrap().keys().filter(|k| *k != "counts" && *k != "times").collect();
        for name in &names {
            match self.kinds.iter().find(|(kind, _)| kind == name) {
                Some((_, rows)) => {
                    differences.extend(rows.differences(name, &expected[*name]).iter().map(|d| format!("{name}: {d}")))
                }
                None => differences.push(format!("no {name}")),
            }
        }
        let more = self.kinds.iter().filter(|(kind, _)| !names.iter().any(|name| name == kind));
        differences.extend(more.map(|(kind, _)| format!("a {kind} that C# doesn't have")));
        differences
    }
}

fn node_row(node: FxNodeRef) -> Row {
    let config = node.config().and_then(|c| node.def().configs.iter().position(|other| std::ptr::eq(c, other)));
    Row::default().matrix(node.world()).add(&[
        node.def().kind as i32 as f32,
        config.map_or(-1.0, |i| i as f32),
        node.is_expired().into(),
        node.is_dead().into(),
        node.age(),
        node.active_time(),
        node.fade_alpha(),
        node.particles().len() as f32,
        node.children().count() as f32,
    ])
}

fn billboard_row(b: &FxBillboardInstance) -> Row {
    let row = Row::default().vector(b.position).vector2(b.size).vector(b.rotation).add(&[b.frame]).vector4(b.color);
    let row = row.add(&[b.alpha_threshold, b.alpha_fade_threshold, b.depth_offset]);
    let row = row.vector(b.node_right).vector(b.node_up);
    b.layer_uvs.into_iter().chain(b.layer_colors).fold(row, Row::vector4)
}

fn segment_row(s: &FxSegment) -> Row {
    let row = [s.a, s.b, s.half_a, s.half_b].into_iter().fold(Row::default(), Row::vector);
    let numbers = [s.u0, s.u1, s.v0, s.frame, s.alpha_threshold, s.alpha_fade_threshold];
    row.vector4(s.color_a).vector4(s.color_b).add(&numbers)
}

fn flare_row(f: &FxLensFlareInstance) -> Row {
    let numbers = [f.offset, f.reflection as f32, f.attenuation_radius, f.source_size];
    Row::default().vector(f.position).vector2(f.size).vector4(f.color).add(&numbers)
}

fn gpu_row(system: &FxGpuSystem, p: &FxGpuParticle, node: &FxNodeRef, host: &dyn FxHost) -> Row {
    let row = Row::default().vector(p.position).vector(p.velocity).vector(p.acceleration).add(&[p.age, p.duration]);
    let row = row.vector2(p.size).vector2(p.growth).vector2(p.growth_acceleration);
    let row = row.add(&[p.rotation, p.angular_speed, p.angular_acceleration]).vector4(p.color_offset);
    let row = row.add(&[p.frame, p.next_turn, p.spark_length, p.spark_width]);
    row.vector4(system.color_of(p, node, host)).add(&[system.frame_of(p)])
}
