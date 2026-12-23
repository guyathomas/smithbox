//! What the definition of an effect holds, also what isn't seen when it runs but the renderers read.

use crate::snapshot::{is_close, number, Row};
use crate::{bits_of, hash, lines, EFFECTS};
use sb_fxmodel::fx_runtime::*;
use serde_json::Value;

#[test]
fn definitions_are_the_same() {
    let effects = lines("definitions.json");
    for expected in &effects {
        let name = expected["name"].as_str().unwrap();
        let def = &EFFECTS[name].def;
        assert_eq!(expected["id"], def.id, "{name}");
        let FxStateLogic::Fxr(states) = &def.states else { panic!("{name}") };
        assert_eq!(expected["states"], states.len(), "{name}");
        assert_eq!(expected["untyped"], def.untyped_actions, "{name}");
        assert!(def.unmapped.is_empty());

        let mut nodes = expected["nodes"].as_array().unwrap().iter();
        let mut open = vec![&def.root];
        while let Some(node) = open.pop() {
            assert!(node.source.is_some());
            compare_node(name, nodes.next().unwrap(), node);
            open.extend(node.children.iter().rev());
        }
        assert!(nodes.next().is_none(), "{name}");
    }
    assert_eq!(effects.len(), EFFECTS.len());
}

fn compare_node(name: &str, expected: &Value, node: &FxNodeDef) {
    let proxy = match node.proxy {
        Some(FxProxyTarget::Effect(id)) => id,
        _ => -1,
    };
    let row = [node.kind as i32, node.children.len() as i32, proxy];
    assert_eq!(expected["node"], serde_json::json!(row), "{name}");
    assert_eq!(expected["map"], serde_json::json!(node.state_map), "{name}");
    let configs = expected["configs"].as_array().unwrap();
    assert_eq!(configs.len(), node.configs.len(), "{name}");
    for (expected, config) in configs.iter().zip(&node.configs) {
        assert!(config.source.is_some());
        if expected.is_string() {
            assert_eq!(*expected, hash(config_words(config)), "{name}: {config:?}");
            continue;
        }
        compare_row(name, &expected["numbers"], &config_row(config));
        assert_eq!(expected["values"], which_values(config), "{name}: {expected}");
        assert_eq!(expected["levels"], serde_json::json!(config.lod_thresholds), "{name}");
        assert_eq!(expected["weights"], serde_json::json!(config.select_weights), "{name}");
        let appearances = expected["appearances"].as_array().unwrap();
        assert_eq!(appearances.len(), config.appearances.len(), "{name}: {expected}");
        for (expected, appearance) in appearances.iter().zip(&config.appearances) {
            assert!(appearance.source.is_some());
            assert_eq!(expected[0], appearance.name, "{name}");
            assert_eq!(expected[1], i32::from(appearance.is_particle), "{name}: {expected}");
            compare_row(&format!("{name}, {}", appearance.name), &expected[2], &appearance_row(&appearance.content));
        }
    }
}

/// All that is compared of a config, for those of which there is only a hash.
fn config_words(config: &FxConfigDef) -> impl Iterator<Item = u32> {
    let ints = |items: Option<&[i32]>| match items {
        Some(items) => [items.len() as u32].into_iter().chain(items.iter().map(|&v| v as u32)).collect(),
        None => vec![u32::MAX],
    };
    let mut words: Vec<_> = config_row(config).0.into_iter().map(bits_of).collect();
    words.extend(which_values(config).chars().map(|c| u32::from(c == '1')));
    words.extend(ints(config.lod_thresholds.as_ref().map(<[i32; 5]>::as_slice)));
    words.extend(ints(config.select_weights.as_deref()));
    for appearance in &config.appearances {
        words.extend(appearance.name.chars().map(u32::from).chain([appearance.is_particle.into()]));
        words.extend(appearance_row(&appearance.content).0.into_iter().map(bits_of));
    }
    words.into_iter()
}

fn compare_row(name: &str, expected: &Value, row: &Row) {
    let numbers = expected.as_array().unwrap();
    let is_same = numbers.len() == row.0.len()
        && numbers.iter().zip(&row.0).all(|(e, &a)| is_close(number(e), a.into(), number(e).abs(), 1e-5));
    assert!(is_same, "{name}: {expected} expected, but {:?}", row.0);
}

fn config_row(c: &FxConfigDef) -> Row {
    let row = Row::default().add(&[c.delay, c.attachment as f32]).vector(c.offset).vector(c.rotation);
    row.vector(c.offset_variance).vector(c.rotation_variance).add(&[
        c.node_move as i32 as f32,
        c.emitter as i32 as f32,
        c.shape as i32 as f32,
        c.direction as f32,
        c.emit_inside.into(),
        c.cylinder_y_axis.into(),
        c.spread as i32 as f32,
        c.particle_attachment as f32,
        c.uniform_scale.into(),
        c.particle_move as i32 as f32,
        c.particle_follow_rotation.into(),
        c.node_force_move as i32 as f32,
        c.particle_force_move as i32 as f32,
        c.termination as i32 as f32,
    ])
}

fn which_values(c: &FxConfigDef) -> String {
    let start = [&c.duration, &c.node_speed_z, &c.node_speed_multiplier_z, &c.node_acceleration_z];
    let start = start.into_iter().chain([&c.node_acceleration_multiplier_z, &c.node_acceleration_y]);
    let spins = c.node_spin.iter().any(|axis| axis.speed.is_some());
    let rest = [
        &c.interval,
        &c.per_emission,
        &c.total_emissions,
        &c.max_concurrent,
        &c.threshold,
        &c.shape_radius,
        &c.shape_size_x,
        &c.shape_size_y,
        &c.shape_size_z,
        &c.shape_height,
        &c.shape_distribution,
        &c.spread_angle,
        &c.spread_angle_x,
        &c.spread_angle_y,
        &c.spread_distribution,
        &c.particle_duration,
        &c.particle_speed,
        &c.particle_scale_x,
        &c.particle_color,
        &c.particle_gravity,
        &c.particle_move_speed,
        &c.particle_acceleration,
        &c.particle_follow_factor,
        &c.node_force_value,
        &c.particle_force_value,
        &c.fade_duration,
    ];
    let exists = start.map(Option::is_some).chain([c.node_translation.is_some(), spins]);
    exists.chain(rest.map(Option::is_some)).map(|exists| if exists { '1' } else { '0' }).collect()
}

fn appearance_row(appearance: &FxAppearance) -> Row {
    match appearance {
        FxAppearance::None => Row::default(),
        FxAppearance::Billboard(def) => billboard_row(def),
        FxAppearance::Tracer(def) => tracer_row(def),
        FxAppearance::Line(def) => Row(vec![3.0, def.is_quad.into(), def.blend_mode as f32]),
        FxAppearance::Model(def) => model_row(def),
        FxAppearance::Light(def) => Row(vec![5.0, def.is_spot.into()]),
        FxAppearance::Force(def) => force_row(def),
        FxAppearance::LensFlare(def) => flare_row(def),
        FxAppearance::LightShaft(def) => {
            let numbers = [def.texture, def.blend_mode, def.layers].map(|v| v as f32);
            Row(vec![8.0]).add(&numbers).add(&[def.spread, def.weight])
        }
        FxAppearance::GpuParticles(def) => gpu_row(def),
    }
}

fn distances(d: &FxViewDistances) -> [f32; 6] {
    [d.min_fade, d.min, d.max_fade, d.max, d.min_threshold, d.max_threshold]
}

fn billboard_row(b: &FxBillboardDef) -> Row {
    let row = Row(vec![1.0, b.kind as i32 as f32]).add(&b.textures.map(|v| v as f32));
    let row = row.add(&[b.blend_mode, b.orientation, b.columns, b.total_frames].map(|v| v as f32));
    row.add(&[
        b.interpolate_frames.into(),
        b.depth_blend.into(),
        b.uniform_scale.into(),
        b.scale_before_rotation.into(),
        b.premultiply_alpha.into(),
        b.layer_opacity_mode as f32,
        b.octagonal.into(),
        b.scale_variation_x,
        b.scale_variation_y,
    ])
    .add(&distances(&b.distances))
    .add(&[b.distortion_mode as f32, b.distortion_shape as f32, b.iterations as f32])
}

fn tracer_row(t: &FxTracerDef) -> Row {
    let ints = [t.texture, t.blend_mode, t.orientation, t.columns, t.total_frames, t.concurrent_segments];
    Row(vec![2.0]).add(&ints.map(|v| v as f32)).add(&[
        t.segment_interval,
        t.segment_duration,
        t.fade_out_time,
        t.attached_uv.into(),
        t.premultiply_alpha.into(),
    ])
}

fn model_row(m: &FxModelDef) -> Row {
    let row = Row(vec![4.0, m.model as f32, m.orientation as f32, m.uniform_scale.into()]);
    let row = row.add(&m.scale_variation).add(&[m.blend_mode.is_some().into()]);
    let row = row.add(&[m.blend_mode_value, m.columns, m.total_frames, m.anibnd, m.animation].map(|v| v as f32));
    row.add(&[m.loop_animation.into(), m.animation_speed, m.is_effect_colored().into()])
}

fn force_row(f: &FxForceDef) -> Row {
    let (shape, size) = match f.shape {
        FxForceShape::Boundless => (0.0, vec![]),
        FxForceShape::Sphere { radius } => (1.0, vec![radius]),
        FxForceShape::Box { size } => (2.0, vec![size.x, size.y, size.z]),
        FxForceShape::Cylinder { height, radius } => (3.0, vec![height, radius]),
        FxForceShape::SquarePrism { height, apothem } => (4.0, vec![height, apothem]),
    };
    let numbers = [f.force_multiplier, f.random_min, f.random_max, f.noise_scale, f.soft_radius.unwrap_or(-1.0)];
    Row(vec![6.0, f.kind as i32 as f32, shape]).add(&numbers).add(&size)
}

fn flare_row(e: &FxLensFlareDef) -> Row {
    let row = Row(vec![7.0, e.blend_mode as f32, e.source_size]);
    e.layers.iter().flatten().fold(row, |row, layer| {
        let row = row.add(&[layer.texture as f32, layer.count as f32, layer.uniform_scale.into()]);
        let row = row.add(&[layer.scale_variation_x, layer.scale_variation_y, layer.reflection as f32]);
        let row = row.add(&[layer.offset, layer.offset_variation, layer.attenuation_radius]);
        row.vector4(layer.color_multiplier)
    })
}

fn gpu_row(g: &FxGpuParticleDef) -> Row {
    let row = Row(vec![9.0, g.is_spark.into(), g.shape as f32]).vector(g.emitter_size).vector(g.emitter_rotation);
    let row =
        row.add(&[g.distribution]).add(&[g.per_emission, g.per_emission_min, g.per_emission_max].map(|v| v as f32));
    let row = row.add(&[g.interval_min, g.interval_max, g.emission_limit.unwrap_or(-1) as f32, g.duration]);
    let row = row.vector(g.offset).vector(g.speed);
    let row = row.add(&[g.texture, g.blend_mode, g.columns, g.total_frames, g.max_frame_index].map(|v| v as f32));
    let row = row.add(&[g.random_frame.into(), g.trace.into(), g.trace_length]).add(&distances(&g.distances));
    row.add(&[g.follow_factor.as_ref().map_or(-9.0, |factor| factor.scalar(&FxEvalContext::default()))])
}

#[test]
fn states_without_a_config_of_their_own_have_that_of_the_first() {
    let map = Some(&[1, 0, -1, 7][..]);
    let configs = [-1, 0, 1, 2, 3, 4, i32::MIN].map(|state| config_index(map, 2, state));
    assert_eq!(configs, [Some(1), Some(1), Some(0), None, None, Some(1), Some(1)]);
    assert_eq!([None, Some(&[][..])].map(|map| config_index(map, 1, 5)), [Some(0); 2]);
    assert_eq!(config_index(None, 0, 0), None);
}
