//! Read-only answers for the interpreter. Manual input still controls every query
//! for which neither the selected rows nor the current scene give an answer.
use super::{geometry::Scene, time::Time, walking::Walking};
use crate::sim::{self, LuaNpc, LuaNpcState, LuaScene, LuaWorld};
use ed_param::bank::ParamBanks;
use sb_contract::Project;
use sb_settings::LuaEditorSettings;

#[derive(Clone, Copy, Default)]
pub(super) struct Role {
    pub id: Option<i32>,
    pub changes_in: Option<f32>,
}

impl Role {
    pub fn at(cfg: &LuaEditorSettings, now: f32) -> Self {
        let attack = cfg.LuaEditor_Team_Attack_Time.max(0.);
        let cycle = attack + cfg.LuaEditor_Team_Surround_Time.max(0.);
        match cfg.LuaEditor_Team_Role_Mode {
            1 if cycle > 0. => {
                let pos = now % cycle;
                Self {
                    id: Some(i32::from(pos >= attack)),
                    changes_in: Some(if pos < attack { attack - pos } else { cycle - pos }),
                }
            }
            0 | 1 => Self { id: Some(0), changes_in: None },
            _ => Self::default(),
        }
    }
}

pub(super) struct Answers<'a> {
    pub scene: Scene,
    pub role: Role,
    pub npc: Option<&'a LuaNpc>,
    pub think: Option<u32>,
    pub time: &'a Time,
    pub walking: Option<&'a Walking>,
    pub banks: Option<&'a ParamBanks>,
}

impl Answers<'_> {
    pub fn world(&self, editing: bool) -> LuaWorld<'_> {
        LuaWorld {
            scene: (editing || self.scene.character.is_some()).then_some(&self.scene as &dyn LuaScene),
            npc: Some(self),
        }
    }
    pub fn from_project<'a>(
        project: &'a Project,
        cfg: &LuaEditorSettings,
        actors: &'a super::actors::Actors,
    ) -> Answers<'a> {
        Answers {
            scene: actors.scene(),
            role: Role::at(cfg, actors.time.now),
            npc: actors.npc.as_ref(),
            think: actors.think(),
            time: &actors.time,
            walking: actors.walking.as_ref(),
            banks: project.parts.get::<ParamBanks>().ok(),
        }
    }
}

impl LuaNpcState for Answers<'_> {
    fn map_hit_radius(&self) -> Option<f64> {
        self.npc?.map_hit_radius
    }
    fn has_sp_effect(&self, id: i32) -> bool {
        self.npc.is_some_and(|npc| npc.has_resident_sp_effect(id)) || self.time.has(id)
    }
    fn think_param(&self, field: &str) -> Option<f64> {
        sim::read_field(self.banks?, self.think?, field)
    }
    fn target_has_sp_effect(&self, id: i32) -> bool {
        self.walking.is_some_and(|w| w.effects.get(&id).is_some_and(|&until| until >= self.time.now))
    }
    fn is_target_guarding(&self) -> Option<bool> {
        Some(self.walking?.guarding)
    }
    fn team_role(&self) -> Option<f64> {
        self.role.id.map(f64::from)
    }
}
