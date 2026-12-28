//! One draw for each appearance, or for each layer of a lens flare.
use sb_contract::Result;
use sb_fxmodel::fx_runtime::{
    across, FxAppearance, FxAppearanceDef, FxBillboardInstance, FxBillboardKind, FxGpuParticleDef, FxHost,
    FxLensFlareInstance, FxNodeRef, FxParticleOutput, FxSegment,
};
use sb_io::{Vector3, Vector4};
use sb_render::fx::{Batch, Billboard, Material, Quad};
use sb_render::viewport_host::Stage;
use sb_viewport::BoundingBox;
use std::collections::HashMap;

use super::{failed, resources::Resources, Settings, Stats};

const SEGMENT: u32 = 100;
const FLARE: u32 = 101;
const IDLE: u32 = 120;
type Key = (usize, usize);

struct Draw {
    batch: Batch<Billboard>,
    idle: u32,
}

#[derive(Default)]
pub(super) struct Billboards {
    quad: Option<Quad>,
    draws: HashMap<Key, Draw>,
}

#[derive(Default)]
struct Group {
    items: Vec<(f32, Billboard)>,
    bounds: Option<BoundingBox>,
    material: Material,
}

impl Group {
    fn grow(&mut self, bounds: BoundingBox) {
        self.bounds = Some(self.bounds.map_or(bounds, |b| b.combine(bounds)));
    }

    fn quad(&mut self, distance: f32, b: Billboard, stats: &mut Stats) {
        let radius = b.rows[1].x.abs().max(b.rows[1].y.abs());
        self.grow(BoundingBox::around(b.rows[0].xyz(), Vector3::splat(radius)));
        self.items.push((distance, b));
        stats.billboards += 1;
    }

    fn segment(&mut self, distance: f32, s: &FxSegment, stats: &mut Stats) {
        let half = s.half_a.abs().max(s.half_b.abs());
        self.grow(BoundingBox::new(s.a.min(s.b) - half, s.a.max(s.b) + half));
        let mut rows = [Vector4::ZERO; 12];
        rows[0] = s.a.extend(0.);
        rows[1] = Vector4::new(1., 1., s.frame, 0.);
        rows[2] = s.color_a;
        rows[4] = Vector4::new(s.u0, s.v0, s.u1 - s.u0, 1.);
        rows[5] = s.half_a.extend(0.);
        rows[6] = s.half_b.extend(0.);
        rows[7] = s.color_b;
        rows[10] = s.b.extend(0.);
        let mut b = Billboard { rows };
        b.set_thresholds(s.alpha_threshold, s.alpha_fade_threshold);
        self.items.push((distance, b));
        stats.segments += 1;
    }
}

fn pack(instance: FxBillboardInstance) -> Billboard {
    let mut b = Billboard::new(instance.position, instance.size, instance.color);
    let r = instance.rotation * (std::f32::consts::PI / 180.);
    b.rows[0].w = r.z;
    b.rows[1].z = instance.frame;
    b.rows[3] = Vector4::new(r.x, r.y, 0., instance.depth_offset);
    b.set_thresholds(instance.alpha_threshold, instance.alpha_fade_threshold);
    b.rows[4..7].copy_from_slice(&instance.layer_uvs);
    b.rows[7..10].copy_from_slice(&instance.layer_colors);
    b.rows[10] = instance.node_right.extend(0.);
    b.rows[11] = instance.node_up.extend(0.);
    b
}

fn flare(f: FxLensFlareInstance) -> Billboard {
    let mut b = Billboard::new(f.position, f.size, f.color);
    b.rows[3] = Vector4::new(f.offset, f.reflection as f32, 0., f.attenuation_radius);
    b.rows[6] = Vector4::new(f.source_size, 0., 0., 0.);
    b
}

pub(super) struct Frame<'a> {
    pub settings: &'a Settings,
    pub files: &'a Resources,
    pub eye: Vector3,
    host: &'a dyn FxHost,
    groups: HashMap<Key, Group>,
    segments: Vec<FxSegment>,
}

impl<'a> Frame<'a> {
    pub fn new(settings: &'a Settings, files: &'a Resources, eye: Vector3, host: &'a dyn FxHost) -> Self {
        Self { settings, files, eye, host, groups: HashMap::new(), segments: Vec::new() }
    }

    fn group(&mut self, look: &FxAppearanceDef, layer: usize) -> &mut Group {
        // The display keeps the library alive as long as any group uses its definitions.
        self.groups.entry((std::ptr::from_ref(look) as usize, layer)).or_insert_with(|| Group {
            material: material(&look.content, layer, self.settings.brightness, |id, kind| self.files.texture(id, kind)),
            ..Group::default()
        })
    }

    pub fn add(&mut self, p: &FxParticleOutput, look: &FxAppearanceDef, stats: &mut Stats) {
        if !self.settings.billboards {
            return;
        }
        let eye = self.eye;
        let distance = eye.distance(p.position);
        match &look.content {
            FxAppearance::Billboard(d) => {
                if d.is_screen_effect() && !self.settings.screen_effects {
                    return;
                }
                let Some(mut b) = d.evaluate(p, self.host) else { return };
                let distance = eye.distance(b.position);
                b.color.w *= d.distances.fade(distance);
                if b.color.w <= 0. {
                    return;
                }
                stats.screen_effects |= d.is_screen_effect();
                self.group(look, 0).quad(distance, pack(b), stats);
            }
            FxAppearance::LensFlare(d) if self.settings.lens_flares => {
                for (layer, l) in d.layers.iter().enumerate() {
                    let Some(l) = l else {
                        continue;
                    };
                    for i in 0..l.count.max(0) as usize {
                        if let Some(f) = d.evaluate(p, layer, i, self.host) {
                            self.group(look, layer).quad(distance, flare(f), stats);
                        }
                    }
                }
            }
            FxAppearance::LightShaft(d) if self.settings.lens_flares => {
                for i in 0..d.layers.max(0) as usize {
                    if let Some(f) = d.evaluate(p, i, self.host) {
                        self.group(look, 0).quad(distance, flare(f), stats);
                    }
                }
            }
            FxAppearance::Tracer(_) | FxAppearance::Line(_) => {
                let mut segments = std::mem::take(&mut self.segments);
                segments.clear();
                match &look.content {
                    FxAppearance::Tracer(d) => d.segments(p, eye, self.host, &mut segments),
                    FxAppearance::Line(d) => segments.extend(d.evaluate(p, eye, self.host)),
                    _ => (),
                }
                if !segments.is_empty() {
                    let batch = self.group(look, 0);
                    for s in &segments {
                        batch.segment(eye.distance((s.a + s.b) * 0.5), s, stats);
                    }
                }
                self.segments = segments;
            }
            _ => (),
        }
    }

    pub fn gpu(&mut self, node: FxNodeRef, stats: &mut Stats) {
        if !(self.settings.billboards && self.settings.gpu_particles) {
            return;
        }
        let eye = self.eye;
        for (appearance, system) in node.gpu_systems() {
            let d = system.def();
            for p in system.particles() {
                let mut color = system.color_of(p, &node, self.host);
                let distance = eye.distance(p.position);
                color.w *= d.distances.fade(distance);
                if color.w <= 0. {
                    continue;
                }
                let frame = system.frame_of(p);
                let batch = self.group(appearance, 0);
                if d.is_spark || d.trace {
                    let speed = p.velocity.length();
                    let dir = if speed > 1e-5 { p.velocity / speed } else { Vector3::UNIT_Y };
                    let (length, width) = if d.is_spark {
                        (p.spark_length, p.spark_width)
                    } else {
                        ((speed * d.trace_length * FxGpuParticleDef::FRAME_INTERVAL).max(p.size.y), p.size.x)
                    };
                    let half = across(dir, eye - p.position) * (width * 0.5);
                    let s = FxSegment {
                        a: p.position - dir * length,
                        b: p.position,
                        half_a: half,
                        half_b: half,
                        color_a: color,
                        color_b: color,
                        u1: 1.,
                        frame,
                        ..Default::default()
                    };
                    batch.segment(distance, &s, stats);
                } else {
                    let mut b = Billboard::new(p.position, p.size, color);
                    b.rows[0].w = p.rotation.to_radians();
                    b.rows[1].z = frame;
                    batch.quad(distance, b, stats);
                }
            }
        }
    }
}

impl Billboards {
    pub fn update(&mut self, stage: &Stage, frame: Frame, stats: &mut Stats) -> Result<()> {
        if !frame.settings.billboards {
            self.draws.clear();
            return Ok(());
        }
        for (key, draw) in &mut self.draws {
            if !frame.groups.contains_key(key) {
                if draw.idle == 0 {
                    draw.batch.set_particles(&[], BoundingBox::default()).map_err(failed)?;
                }
                draw.idle += 1;
            }
        }
        self.draws.retain(|_, d| d.idle <= IDLE);
        for (key, mut group) in frame.groups {
            let Some(bounds) = group.bounds else { continue };
            if self.quad.is_none() {
                self.quad = Some(Quad::new(&stage.scene).map_err(failed)?);
            }
            let Some(quad) = &self.quad else { continue };
            let draw = match self.draws.entry(key) {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e) => {
                    e.insert(Draw { batch: Batch::billboards(&stage.scene, quad).map_err(failed)?, idle: 0 })
                }
            };
            draw.idle = 0;
            if draw.batch.look().material != group.material {
                draw.batch.change(|look| look.material = group.material);
            }
            group.items.sort_by(|a, b| b.0.total_cmp(&a.0));
            let particles: Vec<_> = group.items.into_iter().map(|(_, b)| b).collect();
            draw.batch.set_particles(&particles, bounds).map_err(failed)?;
        }
        stats.batches += self.draws.len();
        Ok(())
    }
}

fn material(look: &FxAppearance, layer: usize, brightness: f32, texture: impl Fn(i32, char) -> u32) -> Material {
    let mut m = Material { brightness, depth_fade: 0.3, ..Default::default() };
    let mode = |mode: i32| mode.clamp(0, 7) as u32;
    let flag = |on, bit| if on { bit } else { 0 };
    match look {
        FxAppearance::GpuParticles(d) => {
            m.flags = Material::DEPTH_BLEND | flag(d.is_spark, Material::SOLID);
            if !d.is_spark {
                m.textures[0] = texture(d.texture, 'a');
            }
            m.columns = d.columns.max(1) as u32;
            m.total_frames = d.total_frames.max(1) as u32;
            m.orientation = if d.is_spark || d.trace { SEGMENT } else { 1 };
            m.blend = mode(d.blend_mode);
        }
        FxAppearance::LightShaft(d) => {
            m.textures[0] = texture(d.texture, 'a');
            m.flags = Material::LENS_FLARE;
            m.orientation = FLARE;
            m.blend = mode(d.blend_mode);
        }
        FxAppearance::LensFlare(d) => {
            if let Some(Some(layer)) = d.layers.get(layer) {
                m.textures[0] = texture(layer.texture, 'a');
            }
            m.flags = Material::LENS_FLARE;
            m.orientation = FLARE;
            m.blend = mode(d.blend_mode);
        }
        FxAppearance::Billboard(d) if d.is_screen_effect() => {
            m.textures[0] = texture(d.textures[0], 'a');
            m.flags = Material::DEPTH_BLEND
                | if d.kind == FxBillboardKind::Distortion {
                    m.textures[1] = texture(d.textures[1], 'n');
                    Material::DISTORTION
                } else {
                    Material::RADIAL_BLUR
                };
            m.orientation = d.orientation.max(0) as u32;
            m.screen_params = d.distortion_mode as u32 | (d.distortion_shape as u32) << 4 | (d.iterations as u32) << 8;
        }
        FxAppearance::Billboard(d) => {
            let multi = d.kind == FxBillboardKind::MultiTexture;
            m.flags = flag(d.interpolate_frames, Material::INTERPOLATE)
                | flag(d.depth_blend, Material::DEPTH_BLEND)
                | flag(d.premultiply_alpha, Material::PREMULTIPLY)
                | flag(multi, Material::MULTI_TEXTURE)
                | flag(!d.scale_before_rotation, Material::ROTATE_BEFORE_SCALE);
            m.textures[0] = texture(d.textures[0], 'a');
            if multi {
                m.layers = 3;
                m.textures[1] = texture(d.textures[1], 'a');
                m.textures[2] = texture(d.textures[2], 'a');
                m.opacity_mode = d.layer_opacity_mode as u32;
            }
            m.columns = d.columns.max(1) as u32;
            m.total_frames = d.total_frames.max(1) as u32;
            m.orientation = if d.kind == FxBillboardKind::PointSprite { 1 } else { d.orientation.max(0) as u32 };
            m.blend = mode(d.blend_mode);
        }
        FxAppearance::Tracer(d) => {
            m.textures[0] = texture(d.texture, 'a');
            m.flags = Material::INTERPOLATE | Material::DEPTH_BLEND | flag(d.premultiply_alpha, Material::PREMULTIPLY);
            m.columns = d.columns as u32;
            m.total_frames = d.total_frames as u32;
            m.orientation = SEGMENT;
            m.blend = mode(d.blend_mode);
        }
        FxAppearance::Line(d) => {
            m.flags = Material::SOLID | Material::DEPTH_BLEND;
            m.orientation = SEGMENT;
            m.blend = mode(d.blend_mode);
        }
        _ => (),
    }
    m
}
