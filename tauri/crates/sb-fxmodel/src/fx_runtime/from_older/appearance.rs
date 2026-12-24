//! What particles look like.

use super::action::{first_number, is_numbered, life, seconds, value, Action};
use super::Builder;
use crate::fx_model::FxValue as Shown;
use crate::fx_runtime::{
    FxAppearance, FxAppearanceDef, FxArgument, FxAxisSpeed, FxBillboardDef, FxBillboardKind, FxBillboardLayer,
    FxConfigDef, FxLightDef, FxLightShaftDef, FxLineDef, FxModelDef, FxModelKind, FxTracerDef, FxValue,
};
use crate::numerics::max;
use sb_fx::ffxdlse::FfxGame;

/// BB writes this or a larger ID for no texture.
const NO_TEXTURE: i32 = 99990;

fn one() -> Option<FxValue> {
    Some(FxValue::constant(&[1.0]))
}

fn texture(action: &Action, name: &str) -> i32 {
    Some(action.int(name, 0)).filter(|&id| id < NO_TEXTURE).unwrap_or(0)
}

/// The first number of a value, for an ID.
fn id_of(value: Option<&Shown>) -> i32 {
    value.and_then(first_number).map_or(0, |id| id as i32)
}

fn around_z(speed: Option<FxValue>) -> [FxAxisSpeed; 3] {
    let still = FxAxisSpeed::default;
    [still(), still(), FxAxisSpeed { speed, multiplier: None }]
}

impl Builder<'_> {
    pub(super) fn read_appearance(&mut self, config: &mut FxConfigDef, action: &Action) {
        let content = self.appearance(config, action);
        config.appearances.push(FxAppearanceDef {
            source: Some(action.id),
            name: action.name.clone().unwrap_or_else(|| format!("a{}", action.type_id)),
            is_particle: true,
            content,
        });
    }

    /// Also sets what an appearance says of the particles themselves, such as how long they live.
    fn appearance(&mut self, config: &mut FxConfigDef, action: &Action) -> FxAppearance {
        let r#type = action.type_id;
        if matches!(r#type, 3 | 61 | 108) {
            return self.model(config, action);
        }
        if let Some(content) = screen_or_trail(config, action) {
            return content;
        }
        if let Some(line) = matches!(r#type, 66 | 82).then_some(action).and_then(line) {
            let is_missing = config.particle_duration.is_none();
            if let Some(duration) = action.get("duration").filter(|_| is_missing) {
                config.particle_duration = life(duration);
            }
            return FxAppearance::Line(line.into());
        }
        if let Some(light) = light(action) {
            return FxAppearance::Light(light.into());
        }
        if let Some(particles) = self.gpu_particles(action) {
            return FxAppearance::GpuParticles(particles.into());
        }
        if matches!(r#type, 20 | 27 | 59 | 70 | 71 | 15000 | 15001 | 15002 | 20002) {
            return FxAppearance::Billboard(billboard(config, action).into());
        }
        self.other_appearance(action)
    }

    /// An appearance whose values aren't all named.
    fn other_appearance(&mut self, action: &Action) -> FxAppearance {
        let r#type = action.type_id;
        let id = action.resource("texture").map(|value| id_of(Some(value)));
        let flat = |kind, id| FxBillboardDef { kind, textures: [id, 0, 0], orientation: 1, ..Default::default() };
        match (r#type, id) {
            (10003, _) if action.has("layers") => return FxAppearance::LightShaft(light_shaft(action).into()),
            (10200 | 10300 | 10301, _) => {
                self.note(format!("force a{type} (named; nothing in BB responds to forces)"));
            }
            // Its texture is a normal map or a mask, so it can't be shown as a picture. (provisional) The size is 1.
            (43 | 107, Some(id)) => {
                let is_distortion = r#type == 43;
                let kind = if is_distortion { FxBillboardKind::Distortion } else { FxBillboardKind::RadialBlur };
                let what = if is_distortion { "distortion" } else { "radial blur" };
                self.note(format!("appearance a{type} ({what}, size unknown)"));
                let sizes = FxBillboardDef { width: one(), height: one(), ..flat(kind, id) };
                return FxAppearance::Billboard(FxBillboardDef { interpolate_frames: false, ..sizes }.into());
            }
            // Sparks, FXR3's GPUSparkParticle. As a picture they would be a square.
            (10008, _) => self.note("appearance a10008 (GPU sparks, not drawn)"),
            (_, Some(id)) => {
                let blend_mode = action.int("blendMode", 2);
                let mut def = FxBillboardDef { blend_mode, ..flat(FxBillboardKind::BillboardEx, id) };
                add_unnamed_colors(&mut def, action);
                self.note(format!("appearance a{type} (texture only)"));
                return FxAppearance::Billboard(def.into());
            }
            (_, None) => self.note(format!("appearance a{type}")),
        }
        FxAppearance::None
    }

    /// (provisional) The size is as that of a billboard, and the effect's colours are on the model.
    fn model(&mut self, config: &mut FxConfigDef, action: &Action) -> FxAppearance {
        // A value of the type that the lists of an effect have as models
        let is_model = |value: &&Shown| {
            let id = value.file_type.as_ref().map(|file_type| file_type.id);
            id == Some(41) || self.game == FfxGame::DES && id == Some(35)
        };
        let of_type = || action.own_values().iter().find(is_model);
        let model = id_of(action.get("modelID").or_else(|| action.resource("model")).or_else(of_type));
        if model <= 0 {
            self.note(format!("appearance a{} (no model id)", action.type_id));
            return FxAppearance::None;
        }

        let [x, y, z] = ["X", "Y", "Z"]
            .map(|axis| action.aged(&format!("scale2{axis}")).or_else(|| action.aged(&format!("scale1{axis}"))));
        let x = x.or_else(one);
        if action.has("scale2X") && action.has("scale1X") {
            add_scale(&mut config.particle_scale_x, action, "scale1X");
            add_scale(&mut config.particle_scale_y, action, "scale1Y");
            add_scale(&mut config.particle_scale_z, action, "scale1Z");
        }
        config.particle_duration = action.get("duration").and_then(life);
        let angle = |name: &str, axis| action.angle(&format!("{name}{axis}"), FxArgument::ParticleAge);
        let def = FxModelDef {
            kind: FxModelKind::Older,
            model,
            size: [x.clone(), y.or_else(|| x.clone()), z.or(x)],
            rotation: ["X", "Y", "Z"].map(|axis| angle("rot", axis)),
            angular_speed: ["X", "Y", "Z"].map(|axis| FxAxisSpeed { speed: angle("rotSpeed", axis), multiplier: None }),
            color1: action.color("color1"),
            color2: action.color("color2").or_else(|| action.color("color")),
            blend_mode_value: action.int("blendMode", 2),
            ..FxModelDef::default()
        };
        FxAppearance::Model(def.into())
    }
}

/// Sets a scale of the particles, unless the emitter has set it.
fn add_scale(scale: &mut Option<FxValue>, action: &Action, name: &str) {
    if scale.is_none() {
        *scale = action.aged(name);
    }
}

/// (provisional) The blend modes have the numbers of FXR3, scale 2 is the size over the particle's life, and scale 1 is
/// a factor of it. A scale without a number is the size.
fn billboard(config: &mut FxConfigDef, action: &Action) -> FxBillboardDef {
    let is_sprite = matches!(action.type_id, 27 | 15002);
    let mut def = FxBillboardDef {
        kind: if is_sprite { FxBillboardKind::PointSprite } else { FxBillboardKind::BillboardEx },
        orientation: 1,
        blend_mode: action.int("blendMode", 2),
        columns: action.int("animFrameSliceCountPerRow", 1).max(1),
        total_frames: action.int("animFrameTotalCount", 1).max(1),
        frame_index: action.aged("animFrameInitial"),
        frame_index_offset: action.aged("animFrameTimeline"),
        color1: action.color("color1"),
        color2: action.color("color2").or_else(|| action.color("color")),
        color3: action.color("color3"),
        rotation: [None, None, action.angle("rotZ", FxArgument::ParticleAge)],
        angular_speed: around_z(action.angle("rotSpeedZ", FxArgument::ParticleAge)),
        ..FxBillboardDef::default()
    };
    let named = action.first(&["textureID", "textureID1"]);
    def.textures[0] = id_of(named.or_else(|| action.resource("texture")));

    // (provisional) The textures move and are combined as those of FXR3
    let others = [action.int("textureID2", 0), action.int("textureID3", 0)];
    if others.iter().any(|&id| id > 0) {
        def.kind = FxBillboardKind::MultiTexture;
        def.textures[1..].copy_from_slice(&others);
        def.layers = [1, 2, 3].map(|number| {
            let value = |name| action.aged(&format!("tex{number}UV{name}"));
            FxBillboardLayer {
                speed_u: value("ScrollX"),
                speed_v: value("ScrollY"),
                offset_u: value("OffsetX"),
                offset_v: value("OffsetY"),
                ..FxBillboardLayer::default()
            }
        });
    }

    // An axis without a size has that of the other: a15001 only names one
    let width = action.aged("scale2X").or_else(|| action.first_aged(&["scale1X", "scaleX", "scale"]));
    let height = action.aged("scale2Y").or_else(|| action.first_aged(&["scale1Y", "scaleY", "scale"]));
    def.width = width.or_else(|| height.clone()).or_else(one);
    def.height = height.or_else(|| def.width.clone());
    if action.has("scale2X") && action.has("scale1X") {
        add_scale(&mut config.particle_scale_x, action, "scale1X");
        add_scale(&mut config.particle_scale_y, action, "scale1Y");
    }
    // The size of a sprite is its multiplier. Its scale is a random range around 1.
    let multiplier = (def.kind == FxBillboardKind::PointSprite).then_some("scaleMult");
    def.size = multiplier.and_then(|name| action.aged(name)).or_else(|| def.width.clone());

    add_unnamed_colors(&mut def, action);
    // DS2's a20002 doesn't say how long its particles live
    if action.type_id != 20002 || action.has("duration") {
        config.particle_duration = action.get("duration").and_then(life);
    }
    def
}

/// (provisional) The colours of an appearance that doesn't name them, by their types. Those of DS2 have two sequences of
/// colours: first the colour, which often fades, and then what it is multiplied by, which can be above 1.
fn add_unnamed_colors(def: &mut FxBillboardDef, action: &Action) {
    let is_sequence = |value: &&Shown| {
        let name = value.file_type.as_ref().and_then(|file_type| file_type.name.as_deref());
        name.is_some_and(|name| name.starts_with("RGBA") && name.contains("Sequence"))
    };
    let mut sequences = action.own_values().iter().filter(is_sequence);
    let (color, multiplier) = (sequences.next(), sequences.next());
    if let Some(color) = color.filter(|_| def.color1.is_none() && def.color2.is_none()) {
        def.color2 = value(color, FxArgument::ParticleAge);
    }
    if let Some(multiplier) = multiplier.filter(|value| def.color3.is_none() && is_numbered(&value.name)) {
        def.color3 = value(multiplier, FxArgument::ParticleAge);
    }
}

/// A tracer (a40, DS2's a18000), a distortion (a43) or a radial blur (a107, DS2's a20005). None if its values aren't
/// named. (provisional) The width of a tracer is its scale 1, and the modes have the numbers of FXR3.
fn screen_or_trail(config: &mut FxConfigDef, action: &Action) -> Option<FxAppearance> {
    let size = |names: &[&str]| action.first_aged(names).or_else(one);
    match action.type_id {
        40 | 18000 if action.has("textureID") => {
            if let Some(duration) = action.get("duration").filter(|_| config.particle_duration.is_none()) {
                config.particle_duration = seconds(duration);
            }
            let tracer = FxTracerDef {
                texture: action.int("textureID", 0),
                blend_mode: action.int("blendMode", 2),
                width: size(&["scale1X", "scale2X"]),
                segment_duration: max(action.float("trailMaxTime", 1.0), 1.0 / 30.0),
                concurrent_segments: action.int("trailLength", 100).clamp(2, 1000),
                color1: action.color("color"),
                ..FxTracerDef::default()
            };
            Some(FxAppearance::Tracer(tracer.into()))
        }
        43 if action.has("textureID1") => {
            let distortion = FxBillboardDef {
                kind: FxBillboardKind::Distortion,
                // Without a mask, which most have not, all of it bends. The normal map can't stand in for it, as its
                // colour would be on the scene.
                textures: [texture(action, "textureID1"), texture(action, "textureID2"), 0],
                distortion_mode: action.int("distortionMode", 1).clamp(0, 4),
                distortion_shape: action.int("shapeMode", 0).clamp(0, 2),
                orientation: 1,
                width: size(&["scaleX"]),
                height: size(&["scaleY", "scaleX"]),
                intensity: action.aged("distortionIntensity"),
                color1: action.color("color"),
                interpolate_frames: false,
                ..FxBillboardDef::default()
            };
            Some(FxAppearance::Billboard(distortion.into()))
        }
        107 | 20005 if action.has("textureID") || action.has("mask") => {
            let mask = if action.has("mask") { texture(action, "mask") } else { action.int("textureID", 0) };
            let blur = FxBillboardDef {
                kind: FxBillboardKind::RadialBlur,
                textures: [mask, 0, 0],
                orientation: 1,
                width: size(&["width", "scale1X"]),
                height: size(&["height", "scale1Y", "width", "scale1X"]),
                color1: action.color("color"),
                // DS1R has the numbers of BB's blur radius in its scale along Z
                blur_radius: action.first_aged(&["blurRadius", "scale1Z"]),
                interpolate_frames: false,
                ..FxBillboardDef::default()
            };
            Some(FxAppearance::Billboard(blur.into()))
        }
        _ => None,
    }
}

/// A line (a82), or one with a width (a66). None if its values aren't named. The names in the records of DS1 don't fit
/// a66, whose values are found by their order. (provisional) The first colour is that at the particle.
fn line(action: &Action) -> Option<FxLineDef> {
    let is_record = action.has("Unk6_4");
    if !is_record && !action.has("length") {
        return None;
    }
    let is_quad = action.type_id == 66;
    let value = |name| action.aged(name);
    Some(if is_record {
        FxLineDef {
            is_quad,
            blend_mode: action.int("Unk5", 2),
            width: value("Unk6_3"),
            length: value("Unk6_4"),
            color1: action.channels(["Unk6_5", "Unk6_6", "Unk6_7", "Unk6_8"]),
            color2: action.channels(["Unk6_9", "Unk6_10", "Unk6_11", "Unk6_12"]),
            start_color: action.channels(["Unk6_13", "Unk6_14", "Unk6_15", "Unk6_16"]),
            end_color: action.channels(["Unk6_17", "Unk6_18", "Color1R", "Color1G"]),
            width_multiplier: value("Color1B"),
            length_multiplier: value("Color1A"),
            color3: action.channels(["Color2R", "Color2G", "Color2B", "Color2A"]),
            ..FxLineDef::default()
        }
    } else {
        FxLineDef {
            is_quad,
            blend_mode: action.int("blendMode", 2),
            width: value("width"),
            length: value("length"),
            width_multiplier: value("widthMultiplier"),
            length_multiplier: value("lengthMultiplier"),
            color2: value("color2"),
            start_color: value("startColor"),
            end_color: value("endColor"),
            color3: value("color3"),
            ..FxLineDef::default()
        }
    })
}

/// Any appearance with a diffuse colour is a light, and one that reaches far in a direction is a spot light.
/// (provisional) The colour's alpha is how strong it is.
fn light(action: &Action) -> Option<FxLightDef> {
    let value = |name| action.aged(name);
    action.has("diffuseColor").then(|| FxLightDef {
        is_spot: action.has("far"),
        diffuse: value("diffuseColor"),
        diffuse_multiplier: None,
        radius: value("radius"),
        far: value("far"),
        radius_x: value("radiusX"),
        radius_y: value("radiusY"),
    })
}

fn light_shaft(action: &Action) -> FxLightShaftDef {
    let value = |name| action.aged(name);
    FxLightShaftDef {
        texture: texture(action, "texture"),
        blend_mode: action.int("blendMode", 4),
        layers: action.int("layers", 30).clamp(1, FxLightShaftDef::MAX_LAYERS),
        weight: action.float("layerWeight", 1.0).clamp(0.0, 4.0),
        spread: max(action.float("layerSpread", 1.0), 0.0),
        width: value("width"),
        height: value("height"),
        color1: value("color1"),
        color2: value("color2"),
        color3: value("color3"),
    }
}
