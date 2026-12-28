//! Selection, companion definitions and the user's per-script character choices.
use super::{actors::Picks, character::Character, Battle};
use crate::{
    editor::{Library, LuaBank, LuaView, Script},
    sim::{LuaBattleGoal, LuaLibrary, LuaNpc, LuaSituation, NPC_THINK_PARAM},
};
use ed_param::bank::ParamBanks;
use sb_contract::{AppError, DocId, Project, Result};
use sb_project::project_model::ProjectModel;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

const PARAMS: [&str; 3] = ["NpcParam", NPC_THINK_PARAM, "SpEffectParam"];

#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Tables([Option<(DocId, u64)>; 3]);
impl Tables {
    pub fn of(project: &Project) -> Self {
        let banks = project.parts.get::<ParamBanks>().ok();
        Self(PARAMS.map(|key| {
            let data = banks?.primary.get(key)?;
            Some((data.id, data.changes()))
        }))
    }
}

#[derive(Default)]
pub(super) struct Book {
    pub id: Option<u32>,
    pub revision: u32,
    pub name: String,
    pub character: Option<String>,
    pub goal: Option<i32>,
    pub why: Option<&'static str>,
    pub table: Option<String>,
    pub characters: HashSet<String>,
    pub tables: Tables,
    pub saved: HashMap<u32, Picks>,
    pub stamps: Option<Arc<Library>>,
    pub library: Arc<LuaLibrary>,
    pub files: Option<usize>,
}

pub(super) fn selected(project: &Project) -> Result<Option<&Script>> {
    let bank = project.parts.get::<LuaBank>()?;
    Ok(project.parts.get::<LuaView>()?.shown(bank).filter(|s| s.text().is_some()))
}

impl Book {
    pub fn matches(&self, project: &Project) -> bool {
        let Ok(script) = selected(project) else { return false };
        self.id == script.map(|s| s.id) && self.revision == script.map_or(0, |s| s.revision)
    }
    fn read_names(&mut self, p: &Project) -> Result<bool> {
        let files = p.parts.get::<ProjectModel>()?.locator.files();
        if self.files == Some(files.len()) {
            return Ok(false);
        }
        self.files = Some(files.len());
        self.characters = files
            .iter()
            .filter(|f| f.extension.eq_ignore_ascii_case("chrbnd") && f.name.starts_with('c') && f.name.len() == 5)
            .map(|f| f.name.to_ascii_lowercase())
            .collect();
        Ok(true)
    }
    fn pick(&self, banks: Option<&ParamBanks>, previous: &Picks) -> Picks {
        let mut picks = previous.clone();
        if let Some(row) = banks.and_then(|b| {
            LuaNpc::rows_for_goal(b, self.goal, self.character.as_deref(), &self.characters).first().copied()
        }) {
            picks.npc = Some(row);
        } else if let Some(name) = self.character.as_ref().filter(|name| self.characters.contains(*name)) {
            picks.character = Some(Character::direct(name.clone()));
            picks.npc = None;
        }
        picks.think = None;
        picks
    }
    fn npc(&self, banks: Option<&ParamBanks>, uid: u32) -> Option<LuaNpc> {
        LuaNpc::read(banks?, uid, &self.characters, self.goal)
    }
}

impl Battle {
    pub fn needs_sync(&self, p: &Project) -> bool {
        if !self.book.matches(p) || self.book.tables != Tables::of(p) {
            return true;
        }
        if let Ok(bank) = p.parts.get::<LuaBank>() {
            if self.book.stamps.as_ref().is_none_or(|stamp| !Arc::ptr_eq(stamp, &bank.library())) {
                return true;
            }
        }
        p.parts.get::<ProjectModel>().is_ok_and(|m| Some(m.locator.files().len()) != self.book.files)
    }

    /// A table change, editor revision or updated library invalidates plans.
    /// Keep only compatible, still-existing inputs from the same script.
    pub fn sync(&mut self, p: &Project, reset: bool) -> Result<()> {
        let script = selected(p)?;
        let bank = p.parts.get::<LuaBank>()?;
        let library = bank.library();
        let changed_library = self.book.stamps.as_ref().is_none_or(|stamp| !Arc::ptr_eq(stamp, &library));
        let changed = !self.book.matches(p);
        let tables = Tables::of(p);
        let catalog = self.book.read_names(p)? || tables != self.book.tables;
        if !reset && !changed_library && !changed && !catalog {
            return Ok(());
        }
        let same = self.book.id == script.map(|s| s.id);
        self.stop();
        self.interrupts.forget_activated();
        self.book.tables = tables;
        self.book.stamps = Some(library);
        if changed_library {
            self.book.library = Arc::new(bank.simulation_library());
        }
        self.book.id = script.map(|s| s.id);
        self.book.name = script.map(|s| s.entry_name.clone()).unwrap_or_default();
        self.book.character = script.and_then(|s| s.character.clone());
        self.book.goal = script.and_then(|s| s.goal_id);
        self.book.revision = script.map_or(0, |s| s.revision);
        self.book.why = None;
        if !same {
            self.book.table = None;
        }
        let previous = self.situation.take();
        self.result = None;
        self.plans = Default::default();
        self.selected = None;
        self.empty_act = None;
        if let Some(text) = script.and_then(Script::text) {
            let parsed = text.parsed();
            let mut goal = LuaBattleGoal::read(parsed, self.book.table.as_deref());
            if goal.is_err() && self.book.table.take().is_some() {
                goal = LuaBattleGoal::read(parsed, None);
            }
            match goal {
                Ok(goal) => {
                    let mut current = LuaSituation::new(Arc::new(goal), self.book.library.clone());
                    if let Some(old) = previous.as_ref().filter(|_| same && !reset) {
                        current.keep_values_of(old);
                    }
                    self.situation = Some(current);
                }
                Err(why) => self.book.why = Some(why.key()),
            }
        }
        let banks = p.parts.get::<ParamBanks>().ok();
        let picks = self.book.id.and_then(|id| self.book.saved.get(&id)).cloned().unwrap_or_else(|| {
            if self.situation.is_some() && (catalog || !same || previous.is_none()) {
                self.book.pick(banks, &self.actors.picks)
            } else {
                self.actors.picks.clone()
            }
        });
        self.select(p, picks, false)?;
        Ok(())
    }

    pub fn select(&mut self, p: &Project, mut picks: Picks, remember: bool) -> Result<()> {
        let banks = p.parts.get::<ParamBanks>().ok();
        let npc = picks.npc.and_then(|uid| self.book.npc(banks, uid));
        if let Some(row) = &npc {
            picks.character = Some(Character { name: row.character.clone(), source: row.source.clone() });
        } else if picks.npc.take().is_some() && remember {
            return Err(AppError::invalid("Unknown or unavailable NpcParam character."));
        }
        if let Some(id) = picks.think {
            let valid = banks.and_then(|b| b.primary.get(NPC_THINK_PARAM)).is_some_and(|d| d.index(id).is_some());
            if !valid {
                if remember {
                    return Err(AppError::invalid("Unknown NpcThinkParam row."));
                }
                picks.think = None;
            }
        }
        for actor in [&mut picks.character, &mut picks.target] {
            if actor.as_ref().is_some_and(|c| !self.book.characters.contains(&c.name)) {
                if remember {
                    return Err(AppError::invalid("Unknown character."));
                }
                *actor = None;
            }
        }
        let new_body = self.actors.picks.character != picks.character;
        let new_target = self.actors.picks.target != picks.target;
        let new_npc = self.actors.npc != npc;
        if new_body || new_npc {
            self.stop();
            self.actors.player.stop();
            self.actors.time.reset();
            self.status = None;
            self.empty_act = None;
            self.actors.fresh = false;
        }
        if new_body {
            self.actors.body = None;
        }
        if new_target {
            self.actors.target = None;
        }
        if remember {
            if let Some(id) = self.book.id {
                self.book.saved.insert(id, picks.clone());
            }
        }
        self.actors.picks = picks;
        self.actors.npc = npc;
        self.actors.problem = None;
        self.stamp = p.new_id();
        self.dirty = true;
        Ok(())
    }
}
