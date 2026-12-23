//! The colours and text that a simulation is shown with (`ProjectileFormat.cs`).

use sb_contract::ProjectType;
use sb_io::Vector4;
use sb_settings::localization::Argument;
use sb_settings::settings::{CastOrientation, ImpactSurface, TargetMotion};
use sb_settings::Localization;

use super::attack::AttackDamage;
use super::definition::Ignored;
use super::result::{End, Origin, ProjectileTrack, SimulationResult, Warnings};
use super::row::label;
use super::simulation::{DURATION_LIMIT, PROJECTILE_LIMIT};

const DEFAULT_CORRECTION: f32 = 100.0;

const GENERATION_COLORS: [Vector4; 6] = [
    Vector4::new(1.0, 0.75, 0.25, 1.0),
    Vector4::new(0.35, 0.75, 1.0, 1.0),
    Vector4::new(0.45, 1.0, 0.5, 1.0),
    Vector4::new(1.0, 0.45, 0.65, 1.0),
    Vector4::new(0.75, 0.55, 1.0, 1.0),
    Vector4::new(1.0, 0.55, 0.3, 1.0),
];

pub const TARGET_COLOR: Vector4 = Vector4::new(1.0, 0.25, 0.25, 1.0);
pub const REACH_COLOR: Vector4 = Vector4::new(1.0, 1.0, 1.0, 1.0);
pub const DAMAGE_COLOR: Vector4 = Vector4::new(1.0, 0.9, 0.35, 1.0);
pub const WALL_COLOR: Vector4 = Vector4::new(0.75, 0.75, 0.85, 1.0);

/// The colour of a bullet, which says how many bullets down the chain from the one fired it is.
pub fn color(generation: usize) -> Vector4 {
    GENERATION_COLORS[generation % GENERATION_COLORS.len()]
}

/// Attack power is shown as it is. Percentages of the attacker's power are only shown when they aren't the usual 100, unless
/// they are the only thing that the attack has.
pub fn damage_text(flat: AttackDamage, correction: AttackDamage, game: ProjectType, words: &Localization) -> String {
    let dark = match game {
        ProjectType::ER | ProjectType::NR => "PROJECTILE_Damage_Holy",
        _ => "PROJECTILE_Damage_Dark",
    };
    let types = [
        ("PROJECTILE_Damage_Physical", flat.physical, correction.physical),
        ("PROJECTILE_Damage_Magic", flat.magic, correction.magic),
        ("PROJECTILE_Damage_Fire", flat.fire, correction.fire),
        ("PROJECTILE_Damage_Lightning", flat.lightning, correction.lightning),
        (dark, flat.dark, correction.dark),
        ("PROJECTILE_Damage_Stamina", flat.stamina, correction.stamina),
    ];
    let parts = types.into_iter().filter_map(|(key, flat, correction)| {
        let corrected = correction > 0.0 && correction != DEFAULT_CORRECTION;
        let name = words.get(key);
        let (power, percent) = (flat.text("0"), correction.text("0"));
        match (flat > 0.0, corrected) {
            (true, true) => Some(format!("{name} {power} ({percent}%)")),
            (true, false) => Some(format!("{name} {power}")),
            (false, true) => Some(format!("{name} {percent}%")),
            (false, false) => None,
        }
    });
    let parts: Vec<_> = parts.collect();
    if !parts.is_empty() {
        return parts.join("  ");
    }
    let has_attackers = correction.physical > 0.0 || correction.magic > 0.0;
    words.get(if has_attackers { "PROJECTILE_Damage_Attacker" } else { "PROJECTILE_Damage_None" }).to_owned()
}

pub fn motion_name(motion: TargetMotion, words: &Localization) -> &str {
    words.get(match motion {
        TargetMotion::Strafe => "PROJECTILE_Motion_Strafe",
        TargetMotion::Advance => "PROJECTILE_Motion_Advance",
        TargetMotion::Circle => "PROJECTILE_Motion_Circle",
        _ => "PROJECTILE_Motion_Still",
    })
}

pub fn orientation_name(orientation: CastOrientation, words: &Localization) -> &str {
    words.get(match orientation {
        CastOrientation::Down => "PROJECTILE_Orientation_Down",
        CastOrientation::Up => "PROJECTILE_Orientation_Up",
        _ => "PROJECTILE_Orientation_Forward",
    })
}

pub fn surface_name(surface: ImpactSurface, words: &Localization) -> &str {
    words.get(match surface {
        ImpactSurface::Water => "PROJECTILE_Surface_Water",
        _ => "PROJECTILE_Surface_Map",
    })
}

/// When a track was fired and what, for the list of them.
pub fn track_label(track: &ProjectileTrack) -> String {
    format!("{}s {}", track.spawn_time.text("F2"), label(track.row_id, track.name.as_deref()))
}

/// Where a track came from and how it ended, with its attack.
pub fn describe_track(
    result: &SimulationResult,
    track: &ProjectileTrack,
    game: ProjectType,
    words: &Localization,
) -> String {
    let parent = track.parent.map_or(0, |parent| result.tracks[parent].row_id);
    let origin = match track.origin {
        Origin::Chain => words.format("PROJECTILE_Origin_Chain", &[&parent]),
        Origin::Interval => words.format("PROJECTILE_Origin_Interval", &[&parent]),
        Origin::Root => words.get("PROJECTILE_Origin_Root").to_owned(),
    };
    let end = match track.end {
        End::HitWall => "PROJECTILE_End_Hit_Wall",
        End::HitGround => "PROJECTILE_End_Hit_Ground",
        End::HitTarget => "PROJECTILE_End_Hit_Target",
        End::TimeLimit => "PROJECTILE_End_Time_Limit",
        End::Expired => "PROJECTILE_End_Expired",
    };
    let mut lines = vec![origin, words.format(end, &[&track.end_time])];
    if let Some(attack) = &track.attack {
        lines.push(words.format("PROJECTILE_Attack", &[&attack.row_id, &attack.radius]));
        lines.push(damage_text(attack.flat, attack.correction, game, words));
    }
    if track.chain_withheld {
        lines.push(words.get("PROJECTILE_Chain_Withheld").to_owned());
    }
    lines.join("\n")
}

/// What the simulation couldn't follow, a sentence each.
pub fn notes(result: &SimulationResult, words: &Localization) -> Vec<String> {
    let limit = PROJECTILE_LIMIT as i32;
    let warnings: [(Warnings, &str, &[&dyn Argument]); 5] = [
        (Warnings::PROJECTILE_LIMIT, "PROJECTILE_Warning_Projectile_Limit", &[&limit]),
        (Warnings::TIME_LIMIT, "PROJECTILE_Warning_Time_Limit", &[&DURATION_LIMIT]),
        (Warnings::MISSING_ROW, "PROJECTILE_Warning_Missing_Row", &[]),
        (Warnings::SELF_REFERENCE, "PROJECTILE_Warning_Self_Reference", &[]),
        (Warnings::ABSORBED_CONDITION, "PROJECTILE_Warning_Absorbed_Condition", &[]),
    ];
    let ignored = [
        (Ignored::HOMING, "PROJECTILE_Ignored_Homing"),
        (Ignored::EMIT_POSITION, "PROJECTILE_Ignored_Emit_Position"),
        (Ignored::FOLLOWING, "PROJECTILE_Ignored_Following"),
        (Ignored::ARC, "PROJECTILE_Ignored_Arc"),
    ];
    let warnings = warnings.into_iter().filter(|(warning, ..)| result.warnings.has(*warning));
    let warnings = warnings.map(|(_, key, arguments)| words.format(key, arguments));
    let ignored = ignored.into_iter().filter(|(behavior, _)| result.ignored.has(*behavior));
    warnings.chain(ignored.map(|(_, key)| words.get(key).to_owned())).collect()
}
