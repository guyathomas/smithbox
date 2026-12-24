//! A definition as text, as the C# generator writes it. A number or value that isn't there is left out, and the others
//! have their place in front.

use sb_fx::fxr3::FxrPropertyFunction;
use sb_fxmodel::fx_runtime::*;
use sb_io::{Vector3, Vector4};

fn bits_of(value: f32) -> u32 {
    if value == 0.0 {
        0
    } else if value.is_nan() {
        1
    } else {
        value.to_bits()
    }
}

fn number(value: f32) -> String {
    if value == value.trunc() && value.abs() < 1e6 {
        (value as i32).to_string()
    } else {
        format!("x{:08X}", bits_of(value))
    }
}

type Values<'a> = Vec<&'a Option<FxValue>>;

fn value_text(value: &FxValue) -> String {
    let (curve, argument) = (value.curve(), value.argument() as i32);
    let is_constant = value.is_constant();
    let numbers: Vec<f32> = match &curve.constant {
        Some(constant) if is_constant => constant.clone(),
        _ => {
            let key = |key: &sb_fx::fxr3::FxrKeyframe| {
                let tangents = key.r#in.iter().chain(&key.out).flatten();
                [key.position].iter().chain(&key.value).chain(tangents).copied().collect::<Vec<_>>()
            };
            curve.keyframes.iter().flat_map(key).collect()
        }
    };
    if let [only] = numbers[..] {
        if is_constant {
            return format!("{argument}({})", number(only));
        }
    }
    let hash = numbers.into_iter().fold(2166136261, |h: u32, v| (h ^ bits_of(v)).wrapping_mul(16777619));
    let function = match curve.function {
        _ if is_constant => "C",
        FxrPropertyFunction::Stepped => "S",
        FxrPropertyFunction::Linear => "L",
        FxrPropertyFunction::Hermite => "H",
        _ => "?",
    };
    let r#loop = if curve.r#loop { "L" } else { "" };
    format!("{argument}{function}{loop}{}#{hash:08X}", curve.components())
}

fn values_text(values: Values) -> String {
    let texts = values.into_iter().enumerate();
    let texts = texts.filter_map(|(i, value)| Some(format!("{i}:{}", value_text(value.as_ref()?))));
    texts.collect::<Vec<_>>().join(" ")
}

#[derive(Default)]
struct Row(Vec<f32>);

impl Row {
    fn add(mut self, numbers: &[f32]) -> Self {
        self.0.extend(numbers);
        self
    }

    fn ints(self, numbers: &[i32]) -> Self {
        self.add(&numbers.iter().map(|&number| number as f32).collect::<Vec<_>>())
    }

    fn vector(self, v: Vector3) -> Self {
        self.add(&[v.x, v.y, v.z])
    }

    fn vector4(self, v: Vector4) -> Self {
        self.add(&[v.x, v.y, v.z, v.w])
    }

    fn text(self) -> String {
        let numbers = self.0.into_iter().enumerate().filter(|&(_, number)| bits_of(number) != 0);
        numbers.map(|(i, value)| format!("{i}={}", number(value))).collect::<Vec<_>>().join(" ")
    }
}

/// One line for each node, before those below it.
pub fn nodes(def: &FxEffectDef) -> Vec<String> {
    let mut lines = Vec::new();
    add_node(&def.root, 0, &mut lines);
    lines
}

fn add_node(node: &FxNodeDef, depth: usize, lines: &mut Vec<String>) {
    let map = node.state_map.as_ref().map_or(String::new(), |map| {
        format!(" [{}]", map.iter().map(ToString::to_string).collect::<Vec<_>>().join(" "))
    });
    let proxy = match &node.proxy {
        Some(FxProxyTarget::Effect(id)) => format!(" plays {id}"),
        Some(FxProxyTarget::Inline(part)) => format!(" part {}", part.id),
        None => String::new(),
    };
    let configs: String = node.configs.iter().map(config_text).collect();
    lines.push(format!("{depth} {:?}{map}{proxy}{configs}", node.kind));
    for child in &node.children {
        add_node(child, depth + 1, lines);
    }
    if let Some(FxProxyTarget::Inline(part)) = &node.proxy {
        add_node(&part.root, depth + 1, lines);
    }
}

fn spin(speeds: &[FxAxisSpeed; 3]) -> Values<'_> {
    speeds.iter().flat_map(|axis| [&axis.speed, &axis.multiplier]).collect()
}

fn config_text(c: &FxConfigDef) -> String {
    let numbers = Row::default().add(&[c.delay, c.attachment as f32]).vector(c.offset).vector(c.rotation);
    let numbers = numbers.vector(c.offset_variance).vector(c.rotation_variance).ints(&[
        c.node_move as i32,
        c.emitter as i32,
        c.shape as i32,
        c.direction,
        c.emit_inside.into(),
        c.cylinder_y_axis.into(),
        c.spread as i32,
        c.particle_attachment,
        c.uniform_scale.into(),
        c.particle_move as i32,
        c.particle_follow_rotation.into(),
        c.node_force_move as i32,
        c.particle_force_move as i32,
        c.termination as i32,
    ]);
    let numbers = numbers.ints(c.lod_thresholds.as_ref().map_or(&[], |levels| levels));
    let mut values: Values = vec![
        &c.duration,
        &c.emission_time,
        &c.interval,
        &c.per_emission,
        &c.total_emissions,
        &c.max_concurrent,
        &c.threshold,
        &c.node_speed_z,
        &c.node_speed_multiplier_z,
        &c.node_acceleration_z,
        &c.node_acceleration_multiplier_z,
        &c.node_acceleration_y,
        &c.node_translation,
    ];
    values.extend(spin(&c.node_spin));
    values.extend([&c.shape_radius, &c.shape_size_x, &c.shape_size_y, &c.shape_size_z, &c.shape_height]);
    values.extend([&c.shape_distribution, &c.spread_angle, &c.spread_angle_x, &c.spread_angle_y]);
    values.extend([&c.spread_distribution, &c.particle_duration, &c.particle_speed]);
    values.extend([&c.particle_scale_x, &c.particle_scale_y, &c.particle_scale_z, &c.particle_color]);
    values.extend([&c.particle_gravity, &c.particle_move_speed, &c.particle_move_speed_multiplier]);
    values.extend([&c.particle_acceleration, &c.particle_acceleration_multiplier, &c.particle_follow_factor]);
    values.extend([&c.node_force_value, &c.node_force_multiplier, &c.particle_force_value]);
    values.extend([&c.particle_force_multiplier, &c.fade_duration]);
    let looks: String = c.appearances.iter().map(appearance_text).collect();
    format!(" | {} / {}{looks}", numbers.text(), values_text(values))
}

fn appearance_text(appearance: &FxAppearanceDef) -> String {
    let (kind, numbers, values) = match &appearance.content {
        FxAppearance::Billboard(def) => billboard(def),
        FxAppearance::Tracer(def) => tracer(def),
        FxAppearance::Line(def) => line(def),
        FxAppearance::Model(def) => model(def),
        FxAppearance::Light(def) => light(def),
        FxAppearance::LightShaft(def) => light_shaft(def),
        FxAppearance::GpuParticles(def) => gpu(def),
        FxAppearance::None => ("None", Row::default(), Vec::new()),
        other => panic!("{other:?}"),
    };
    let mark = if appearance.is_particle { "" } else { "!" };
    format!(" | {}{mark} {kind} {} / {}", appearance.name, numbers.text(), values_text(values))
}

fn billboard(b: &FxBillboardDef) -> (&'static str, Row, Values<'_>) {
    let numbers = Row::default().ints(&[b.kind as i32]).ints(&b.textures).ints(&[
        b.blend_mode,
        b.orientation,
        b.columns,
        b.total_frames,
        b.interpolate_frames.into(),
        b.depth_blend.into(),
        b.uniform_scale.into(),
        b.scale_before_rotation.into(),
        b.premultiply_alpha.into(),
        b.layer_opacity_mode,
        b.octagonal.into(),
    ]);
    let d = &b.distances;
    let numbers = numbers.add(&[b.scale_variation_x, b.scale_variation_y]);
    let numbers = numbers.add(&[d.min_fade, d.min, d.max_fade, d.max, d.min_threshold, d.max_threshold]);
    let numbers = numbers.ints(&[b.distortion_mode, b.distortion_shape, b.iterations]);
    let mut values = vec![&b.width, &b.height, &b.size];
    values.extend(&b.offset);
    values.extend([&b.color1, &b.color2, &b.color3, &b.rgb_multiplier, &b.alpha_multiplier]);
    values.extend([&b.alpha_threshold, &b.alpha_fade_threshold]);
    values.extend(&b.rotation);
    values.extend(spin(&b.angular_speed));
    values.extend([&b.frame_index, &b.frame_index_offset, &b.depth_offset]);
    values.extend([&b.intensity, &b.radius, &b.stir_speed, &b.blur_radius]);
    let of_layers: [fn(&FxBillboardLayer) -> &Option<FxValue>; 7] = [
        |layer| &layer.color,
        |layer| &layer.speed_u,
        |layer| &layer.speed_v,
        |layer| &layer.offset_u,
        |layer| &layer.offset_v,
        |layer| &layer.scale_u,
        |layer| &layer.scale_v,
    ];
    values.extend(of_layers.iter().flat_map(|value| b.layers.iter().map(value)));
    ("Billboard", numbers, values)
}

fn tracer(t: &FxTracerDef) -> (&'static str, Row, Values<'_>) {
    let ints = [t.texture, t.blend_mode, t.orientation, t.columns, t.total_frames, t.concurrent_segments];
    let numbers = Row::default().ints(&ints).add(&[t.segment_interval, t.segment_duration, t.fade_out_time]);
    let mut values = vec![&t.width, &t.width_multiplier, &t.start_fade, &t.end_fade, &t.color1, &t.color2, &t.color3];
    values.extend([&t.rgb_multiplier, &t.alpha_multiplier, &t.alpha_threshold, &t.alpha_fade_threshold]);
    values.extend([&t.frame_index, &t.frame_index_offset, &t.texture_fraction, &t.speed_u, &t.variance_v]);
    ("Tracer", numbers.ints(&[t.attached_uv.into(), t.premultiply_alpha.into()]), values)
}

fn line(l: &FxLineDef) -> (&'static str, Row, Values<'_>) {
    let mut values = vec![&l.length, &l.length_multiplier, &l.width, &l.width_multiplier];
    values.extend([&l.color1, &l.color2, &l.color3, &l.start_color, &l.end_color]);
    values.extend([&l.rgb_multiplier, &l.alpha_multiplier, &l.alpha_threshold]);
    ("Line", Row::default().ints(&[l.is_quad.into(), l.blend_mode]), values)
}

fn model(m: &FxModelDef) -> (&'static str, Row, Values<'_>) {
    let numbers = Row::default().ints(&[m.model, m.orientation, m.uniform_scale.into()]).add(&m.scale_variation);
    let ints = [m.blend_mode_value, m.columns, m.total_frames, m.anibnd, m.animation, m.loop_animation.into()];
    let numbers = numbers.ints(&ints).add(&[m.animation_speed]).ints(&[m.is_effect_colored().into()]);
    let mut values: Values = m.size.iter().chain(&m.rotation).collect();
    values.extend([&m.color1, &m.color2, &m.color3, &m.rgb_multiplier, &m.alpha_multiplier]);
    values.extend(spin(&m.angular_speed));
    values.extend([&m.blend_mode, &m.offset_u, &m.offset_v, &m.speed_u, &m.speed_v]);
    values.extend([&m.speed_multiplier_u, &m.speed_multiplier_v, &m.frame_index, &m.frame_index_offset]);
    ("Model", numbers, values)
}

fn light(l: &FxLightDef) -> (&'static str, Row, Values<'_>) {
    let values = vec![&l.diffuse, &l.diffuse_multiplier, &l.radius, &l.far, &l.radius_x, &l.radius_y];
    ("Light", Row::default().ints(&[l.is_spot.into()]), values)
}

fn light_shaft(s: &FxLightShaftDef) -> (&'static str, Row, Values<'_>) {
    let numbers = Row::default().ints(&[s.texture, s.blend_mode, s.layers]).add(&[s.spread, s.weight]);
    ("LightShaft", numbers, vec![&s.width, &s.height, &s.color1, &s.color2, &s.color3])
}

fn gpu(g: &FxGpuParticleDef) -> (&'static str, Row, Values<'_>) {
    let numbers = Row::default().ints(&[g.is_spark.into(), g.shape]).vector(g.emitter_size).vector(g.emitter_rotation);
    let numbers = numbers.add(&[g.distribution]).ints(&[g.per_emission, g.per_emission_min, g.per_emission_max]);
    let numbers = numbers.add(&[g.interval_min, g.interval_max]);
    let numbers = numbers.ints(&[g.emission_limit.is_some().into(), g.emission_limit.unwrap_or(0)]).add(&[g.duration]);
    let numbers = numbers.vector(g.offset).vector(g.offset_min).vector(g.offset_max);
    let numbers = numbers.vector(g.speed).vector(g.speed_min).vector(g.speed_max);
    let numbers = numbers.vector(g.acceleration_min).vector(g.acceleration_max);
    let numbers = numbers.vector(g.angular_acceleration_min).vector(g.angular_acceleration_max);
    let numbers = match g.rotation {
        FxGpuRotation::Range { rotation, speed } => numbers.add(&[1.0, rotation.0, rotation.1, speed.0, speed.1]),
        FxGpuRotation::Variance { rotation, speed } => {
            assert_eq!((rotation, speed), (0.0, 0.0));
            numbers.add(&[0.0; 5])
        }
    };
    let numbers = [&g.size_x, &g.size_y].into_iter().fold(numbers.ints(&[g.uniform_scale.into()]), |numbers, s| {
        let numbers = numbers.add(&[s.size, s.min, s.max, s.growth_static, s.growth_min, s.growth_max]);
        numbers.add(&[s.growth_acceleration_min, s.growth_acceleration_max])
    });
    let numbers = numbers.add(&[g.size_multiplier]).vector4(g.color_min).vector4(g.color_max);
    let numbers = numbers.add(&[g.rgb_multiplier, g.alpha_multiplier, g.desaturate]).ints(&[g.random_turns.into()]);
    let numbers = numbers.add(&[g.turn_interval_max]).ints(&[
        g.texture,
        g.blend_mode,
        g.columns,
        g.total_frames,
        g.max_frame_index,
        g.random_frame.into(),
        g.trace.into(),
    ]);
    let mut values: Values = g.acceleration.iter().collect();
    values.extend([&g.gravity, &g.follow_factor, &g.angular_acceleration_z, &g.size_x.growth, &g.size_y.growth]);
    values.extend([&g.color, &g.random_turn_angle, &g.spark_length, &g.spark_width]);
    ("GpuParticles", numbers.add(&[g.trace_length]), values)
}
