//! The simulation of bullets: what a row of a bullet or spell param fires, where it flies and what it hits. Package
//! `visual-projectile-sim` (tauri/docs/packages/visual-projectile-sim.md).
//!
//! [`run`] is the simulation itself, which knows nothing of params or projects. [`ProjectileParams`] reads what it needs
//! from the project's params. [`Simulator`], a part of the project, is what the Projectile Editor shows: the selected row,
//! its simulation and the playback.

mod aim;
mod attack;
mod commands;
mod definition;
mod editor;
pub mod format;
mod hits;
mod math;
mod params;
mod queue;
mod result;
mod row;
mod settings;
mod simulation;
mod simulator;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use sb_contract::Registry;

pub use attack::{AttackDamage, AttackDefinition};
pub use commands::{
    EnableSpellBullet, PlaybackControl, ProjectileParam, ProjectileParamList, SelectProjectile, SetupFields,
    ShownProjectile, ShownProjectileRow, SpellBulletState, TrackInfo,
};
pub use definition::{
    attack_id, cast_bullets, child_bullets, flight_effect, hit_effect, spell_bullets, BulletDefinition, ChainCondition,
    ChildPosture, EmitPosition, Ignored, SpellBullet, SpellSlot,
};
pub use editor::ProjectileEditor;
pub use hits::allows_chain;
pub use params::{is_bullet_param, is_spell_param, ProjectileParams};
pub use result::{DamageEvent, End, Origin, ProjectileTrack, Sample, SimulationResult, Warnings};
pub use row::{label, ParamRow};
pub use settings::SimulationSettings;
pub use simulation::{run, DURATION_LIMIT, PROJECTILE_LIMIT, SAMPLE_TIME};
pub use simulator::capture::Still;
pub use simulator::{Playback, Selected, Simulator};

pub fn register(r: &mut Registry) {
    r.editor(Arc::new(ProjectileEditor));
    r.service::<dyn ed_param::ui_shell_lists::RowLink>(Arc::new(ProjectileEditor));
    commands::register(r);
}
