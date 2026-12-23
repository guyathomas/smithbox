use ed_param::bank::ParamDoc;
use sb_contract::{AppError, DocId, Project, ProjectType, Registry, Result};
use sb_params::Param;
use sb_project::project_model::ProjectModel;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::definition::{spell_bullets, BulletDefinition, SpellBullet, SpellSlot};
use super::format::{color, describe_track, notes, track_label};
use super::params::{is_spell_param, ProjectileParams};
use super::row::{label, ParamRow};
use super::simulator::{Playback, Simulator};

pub(super) fn register(r: &mut Registry) {
    r.query("projectile/params", params);
    r.query("projectile/shown", shown);
    r.edit("projectile/select", |project, args: SelectProjectile| {
        let simulator = project.parts.get::<Simulator>()?;
        match args.row {
            Some(row) => simulator.select(project, row),
            None => {
                simulator.clear(project);
                Ok(())
            }
        }
    });
    r.edit("projectile/spell-bullet", |project, args: EnableSpellBullet| {
        project.parts.get::<Simulator>()?.enable(project, args.row, args.bullet, args.enabled)
    });
    r.edit("projectile/play", |project, args: PlaybackControl| {
        let simulator = project.parts.get::<Simulator>()?;
        match args {
            PlaybackControl::Toggle => simulator.toggle_play(project),
            PlaybackControl::Pause => simulator.pause(project),
            PlaybackControl::Stop => simulator.stop(project),
            PlaybackControl::Seek { time } => simulator.seek(project, time),
        }
    });
}

/// The params the editor can show. Which these are changes with a `view-changed` of the editor `param`, when the params were read
/// again, and not with what is in them, so there are no `docs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ProjectileParamList {
    pub params: Vec<ProjectileParam>,
    pub version: u32,
}

/// A param of bullets or spells.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectileParam {
    pub doc: DocId,
    pub name: String,
    pub is_spells: bool,
}

/// Shows a row, or without one nothing.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct SelectProjectile {
    pub row: Option<u32>,
}

/// Turns a bullet of the selected spell on, which plays it from the beginning, or off.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct EnableSpellBullet {
    /// The spell, which has to be the selected row.
    pub row: u32,
    /// Its ID in the game.
    pub bullet: i32,
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum PlaybackControl {
    /// Plays, or pauses. A finished simulation starts over.
    Toggle,
    /// Pauses, as when the editor is hidden.
    Pause,
    /// Goes back to the start.
    Stop,
    /// Goes to a time in seconds, and pauses there.
    Seek { time: f32 },
}

/// The simulation of the selected row. It changes with every `view-changed` of the editor and of the editor `param` (the params
/// were read again), with its `docs`, with the settings, and its texts with the language (`locale-changed`).
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ShownProjectile {
    pub row: Option<ShownProjectileRow>,
    /// Whether there is a simulation, which can be one without tracks.
    pub simulated: bool,
    /// A text to show in the place of a simulation. There is none either when all bullets of a spell are off, or their param
    /// is missing, but that needs no words.
    pub problem: Option<String>,
    /// The bullets in the slots of a spell.
    pub spell_bullets: Vec<SpellBulletState>,
    /// The param that the bullets are in.
    pub bullets: Option<ProjectileParam>,
    /// Which settings the bullets have a use for.
    pub setup: SetupFields,
    /// What the simulation couldn't follow.
    pub notes: Vec<String>,
    pub tracks: Vec<TrackInfo>,
    /// In seconds.
    pub duration: f32,
    pub playing: bool,
    /// Where playback is, in seconds. While it plays this is only true for a moment.
    pub time: f32,
    /// Another number means another simulation.
    pub simulation: u32,
    pub version: u32,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ShownProjectileRow {
    pub doc: DocId,
    /// The name of its param.
    pub param: String,
    pub is_spell: bool,
    pub row: u32,
    /// In the game.
    pub id: i32,
    /// The ID and the name.
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct SpellBulletState {
    /// In the game.
    pub id: i32,
    pub label: String,
    pub enabled: bool,
}

/// What the bullet rows leave to the animation and the shooter, which differs between the games.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SetupFields {
    pub fixed_emit_radius: bool,
    pub emitter_duration: bool,
    pub distance_scale: bool,
    pub distance_up_effect: bool,
}

/// A bullet that was fired.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TrackInfo {
    /// Its row in the project. `None` when it is gone since.
    pub row: Option<u32>,
    /// In the game.
    pub id: i32,
    /// When it was fired and what.
    pub label: String,
    /// Where it came from and how it ended, in several lines.
    pub description: String,
    /// Red, green and blue, from 0 to 1.
    pub color: [f32; 3],
    /// In seconds, like `end`.
    pub start: f32,
    pub end: f32,
}

impl ProjectileParam {
    fn of(doc: &ParamDoc) -> Self {
        Self { doc: doc.id, name: doc.name.clone(), is_spells: is_spell_param(doc) }
    }
}

impl SetupFields {
    /// `bullets` is the param that the bullets are in.
    pub fn of(game: ProjectType, bullets: Option<&Param>) -> Self {
        let has = |field| bullets.is_some_and(|bullets| bullets.column(field).is_some());
        Self {
            // Later games have a field for this
            fixed_emit_radius: matches!(
                game,
                ProjectType::DES | ProjectType::DS1 | ProjectType::DS1R | ProjectType::BB
            ),
            emitter_duration: has("shootInterval"),
            distance_scale: has("dist"),
            distance_up_effect: has("spBulletDistUpRate"),
        }
    }
}

fn params(project: &Project, (): ()) -> Result<ProjectileParamList> {
    let params = ProjectileParams::of(project)?.shown().into_iter().map(ProjectileParam::of).collect();
    Ok(ProjectileParamList { params, version: project.version() })
}

fn shown(project: &Project, (): ()) -> Result<ShownProjectile> {
    let Playback { selected, disabled, result, simulation, playing, time } =
        project.parts.get::<Simulator>()?.shown(project)?;
    let params = ProjectileParams::of(project)?;
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let words = project.shared.get::<Localization>();

    let mut answer = ShownProjectile {
        row: None,
        simulated: result.is_some(),
        problem: None,
        spell_bullets: Vec::new(),
        bullets: None,
        setup: SetupFields::default(),
        notes: Vec::new(),
        tracks: Vec::new(),
        duration: 0.0,
        playing,
        time,
        simulation,
        version: project.version(),
        docs: Vec::new(),
    };
    let Some(selected) = selected else {
        answer.problem = Some(words.get("PROJECTILE_No_Bullet").to_owned());
        return Ok(answer);
    };
    let gone = || AppError::internal("The selected row isn't in its param");
    let doc = params.get(&selected.param).ok_or_else(gone)?;
    let row = doc.index(selected.row).and_then(|index| ParamRow::new(doc.param(), index)).ok_or_else(gone)?;
    let is_spell = is_spell_param(doc);
    let bullets = if is_spell { params.bullets_of_spells() } else { Some(doc) };

    if is_spell {
        let state = |bullet: SpellBullet| SpellBulletState {
            id: bullet.id,
            label: spell_bullet_label(
                bullet,
                bullets.and_then(|bullets| ParamRow::with_id(bullets, bullet.id)),
                &words,
            ),
            enabled: !disabled.contains(&bullet.id),
        };
        answer.spell_bullets = spell_bullets(row).into_iter().map(state).collect();
        if answer.spell_bullets.is_empty() {
            answer.problem = Some(words.get("PROJECTILE_Spell_No_Bullets").to_owned());
        }
    } else if !BulletDefinition::is_readable(row) {
        answer.problem = Some(words.get("PROJECTILE_Unsupported_Layout").to_owned());
    }
    answer.bullets = bullets.map(ProjectileParam::of);
    answer.setup = SetupFields::of(game, bullets.map(ParamDoc::param));
    if let Some(result) = &result {
        answer.notes = notes(result, &words);
        answer.duration = result.duration;
        let info = result.tracks.iter().map(|track| {
            let color = color(track.generation);
            TrackInfo {
                row: bullets.and_then(|bullets| Some(bullets.row_uid(bullets.rows_with_id(track.row_id).next()?))),
                id: track.row_id,
                label: track_label(track),
                description: describe_track(result, track, game, &words),
                color: [color.x, color.y, color.z],
                start: track.spawn_time,
                end: track.end_time,
            }
        });
        answer.tracks = info.collect();
    }
    answer.docs = [doc].into_iter().chain(bullets).chain(params.attacks()).map(|doc| doc.id).collect();
    answer.docs.dedup();
    answer.row = Some(ShownProjectileRow {
        doc: doc.id,
        param: doc.name.clone(),
        is_spell,
        row: selected.row,
        id: row.id(),
        label: row.label(),
    });
    Ok(answer)
}

fn spell_bullet_label(bullet: SpellBullet, row: Option<ParamRow>, words: &Localization) -> String {
    let label = label(bullet.id, row.and_then(ParamRow::name));
    let slot = match bullet.slot {
        SpellSlot::CHARGED => words.get("PROJECTILE_Slot_Charged"),
        SpellSlot::NONE => words.get("PROJECTILE_Slot_None"),
        _ => "",
    };
    // That of an unused slot is empty in English
    if slot.is_empty() {
        label
    } else {
        format!("{label} ({slot})")
    }
}
