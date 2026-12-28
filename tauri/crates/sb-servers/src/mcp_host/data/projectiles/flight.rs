//! The nested flight definition keeps the C# property casing, numeric
//! enums and unrounded values, unlike the sampled simulation report.
use super::*;

pub(super) fn number(x: f32) -> Value {
    // Preserve the round-trip decimal spelling of a single, including
    // integer-valued floats. Converting to f64 first changes it.
    serde_json::from_str(&sb_params::format_f32(x)).unwrap_or(Value::Null)
}
fn damage(d: AttackDamage) -> Value {
    json!({"Physical":number(d.physical),"Magic":number(d.magic),"Fire":number(d.fire),
        "Lightning":number(d.lightning),"Dark":number(d.dark),"Stamina":number(d.stamina),"IsZero":d.is_zero()})
}
pub(super) fn definition(b: &BulletDefinition) -> Value {
    let attack = b.attack.as_ref().map(|a| {
        json!({
            "RowId":a.row_id, "Flat":damage(a.flat), "Correction":damage(a.correction), "Radius":number(a.radius)
        })
    });
    let mut body = serde_json::Map::new();
    body.insert("RowId".into(), json!(b.row_id));
    body.insert("Name".into(), json!(b.name.as_deref()));
    body.insert("Attack".into(), json!(attack));
    body.insert("DamageInterval".into(), json!(number(b.damage_interval)));
    body.insert("Life".into(), json!(number(b.life)));
    body.insert("LifeRandom".into(), json!(number(b.life_random)));
    body.insert("Range".into(), json!(number(b.range)));
    body.insert("GravityInRange".into(), json!(number(b.gravity_in_range)));
    body.insert("GravityOutRange".into(), json!(number(b.gravity_out_range)));
    body.insert("GravityStartTime".into(), json!(number(b.gravity_start_time)));
    body.insert("AccelInRange".into(), json!(number(b.accel_in_range)));
    body.insert("AccelOutRange".into(), json!(number(b.accel_out_range)));
    body.insert("AccelStartTime".into(), json!(number(b.accel_start_time)));
    body.insert("AccelEndTime".into(), json!(number(b.accel_end_time)));
    body.insert("InitialSpeed".into(), json!(number(b.initial_speed)));
    body.insert("MaxSpeed".into(), json!(number(b.max_speed)));
    body.insert("MinSpeed".into(), json!(number(b.min_speed)));
    body.insert("ExternalForce".into(), json!(number(b.external_force)));
    body.insert("Radius".into(), json!(number(b.radius)));
    body.insert("RadiusMax".into(), json!(number(b.radius_max)));
    body.insert("SpreadTime".into(), json!(number(b.spread_time)));
    body.insert("HomingRate".into(), json!(number(b.homing_rate)));
    body.insert("HomingBeginDistance".into(), json!(number(b.homing_begin_distance)));
    body.insert("HomingBeginTime".into(), json!(number(b.homing_begin_time)));
    body.insert("HomingEndDistance".into(), json!(number(b.homing_end_distance)));
    body.insert("HomingStopRange".into(), json!(number(b.homing_stop_range)));
    body.insert("HomingStopAngle".into(), json!(number(b.homing_stop_angle)));
    body.insert("HomingOffset".into(), json!(number(b.homing_offset)));
    body.insert("HomingHeightOffset".into(), json!(number(b.homing_height_offset)));
    body.insert("NoLockTargetDistance".into(), json!(number(b.no_lock_target_distance)));
    body.insert("VolleyCount".into(), json!(b.volley_count));
    body.insert("VolleyInterval".into(), json!(number(b.volley_interval)));
    body.insert("VolleyAngleY".into(), json!(number(b.volley_angle_y)));
    body.insert("VolleyAngleX".into(), json!(number(b.volley_angle_x)));
    body.insert("ShotsPerVolley".into(), json!(b.shots_per_volley));
    body.insert("ShotAngleY".into(), json!(number(b.shot_angle_y)));
    body.insert("ShotAngleX".into(), json!(number(b.shot_angle_x)));
    body.insert("AngleY".into(), json!(number(b.angle_y)));
    body.insert("AngleX".into(), json!(number(b.angle_x)));
    body.insert("AngleYRandom".into(), json!(number(b.angle_y_random)));
    body.insert("AngleXRandom".into(), json!(number(b.angle_x_random)));
    body.insert("ChainChildren".into(), json!(b.chain_children));
    body.insert("ChainCondition".into(), json!(b.chain_condition.0));
    body.insert("ChainDelay".into(), json!(number(b.chain_delay)));
    body.insert("IntervalChildren".into(), json!(b.interval_children));
    body.insert("IntervalMin".into(), json!(number(b.interval_min)));
    body.insert("IntervalMax".into(), json!(number(b.interval_max)));
    body.insert("IntervalWait".into(), json!(number(b.interval_wait)));
    body.insert("IntervalLimit".into(), json!(b.interval_limit));
    body.insert("Howitzer".into(), json!(b.howitzer));
    body.insert("HowitzerAngleMin".into(), json!(number(b.howitzer_angle_min)));
    body.insert("HowitzerAngleMax".into(), json!(number(b.howitzer_angle_max)));
    body.insert("HowitzerSpeedMin".into(), json!(number(b.howitzer_speed_min)));
    body.insert("HowitzerSpeedMax".into(), json!(number(b.howitzer_speed_max)));
    body.insert("EmitPosition".into(), json!(b.emit_position.0));
    body.insert("EmitRadius".into(), json!(b.emit_radius.map(number)));
    body.insert("Posture".into(), json!(b.posture.map(|p| p.0)));
    body.insert("ChildAimedFromOwner".into(), json!(b.child_aimed_from_owner));
    body.insert("ChildInheritsSpeed".into(), json!(b.child_inherits_speed));
    body.insert("PenetratesMap".into(), json!(b.penetrates_map));
    body.insert("PenetratesCharacter".into(), json!(b.penetrates_character));
    body.insert("Ignored".into(), json!(b.ignored.0));
    body.insert("BatchInterval".into(), json!(number(b.batch_interval)));
    body.insert("LockAngle".into(), json!(number(b.lock_angle)));
    body.insert("LeadsTarget".into(), json!(b.leads_target));
    body.insert("DistanceUpRate".into(), json!(number(b.distance_up_rate)));
    body.insert("DamageFalloff".into(), json!(damage(b.damage_falloff)));
    Value::Object(body)
}
