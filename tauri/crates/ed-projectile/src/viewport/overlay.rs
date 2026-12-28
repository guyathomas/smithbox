use sb_contract::ProjectType;
use sb_io::Vector3;
use sb_settings::Localization;
use sb_viewport::CameraView;
use serde::Serialize;
use ts_rs::TS;

use crate::projectile_sim::{format::damage_text, AttackDamage, SimulationResult, SimulationSettings};

#[derive(Clone, Serialize, TS)]
pub(super) struct Damage {
    total: String,
    anchor: Option<[f32; 2]>,
    lines: Vec<(String, f32)>,
}

pub(super) fn project(
    game: ProjectType,
    words: &Localization,
    settings: &SimulationSettings,
    result: &SimulationResult,
    time: f32,
    view: &CameraView,
) -> Option<Damage> {
    if !settings.simulate_target {
        return None;
    }
    let hits = result.damage.partition_point(|hit| hit.time <= time);
    if hits == 0 {
        return None;
    }
    let landed = &result.damage[..hits];
    let total = landed.iter().fold(AttackDamage::default(), |sum, hit| sum + hit.flat());
    let amount = damage_text(total, AttackDamage::default(), game, words);
    let total = words.format("PROJECTILE_Damage_Total", &[&hits, &amount]);
    let target = settings.target_position_at(time) + Vector3::UNIT_Y * settings.target_radius;
    let (point, front) = view.world_to_screen(target);
    let mut damage = Damage { total, anchor: None, lines: Vec::new() };
    if front && view.rect.width > 0 && view.rect.height > 0 {
        damage.anchor = Some([point.x / view.rect.width as f32, point.y / view.rect.height as f32]);
        for hit in landed.iter().rev().take_while(|h| time <= h.time + 1.).take(8) {
            let text = damage_text(hit.flat(), hit.correction(), game, words);
            damage.lines.push((text, (time - hit.time) * 30.));
        }
    }
    Some(damage)
}
