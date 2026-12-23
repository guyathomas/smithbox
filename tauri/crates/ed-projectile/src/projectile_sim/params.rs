use std::cmp::Reverse;

use ed_param::bank::{Bank, ParamBanks, ParamDoc};
use sb_contract::{Project, Result};
use sb_settings::Settings;

use super::attack::AttackDefinition;
use super::definition::BulletDefinition;
use super::result::SimulationResult;
use super::row::ParamRow;
use super::settings::SimulationSettings;
use super::simulation::run;

/// The attacks of the player and of the enemies.
const ATTACK_PARAMS: [&str; 2] = ["AtkParam_Pc", "AtkParam_Npc"];

/// The params the Projectile Editor reads, all from the project's own: bullets, the spells that fire them, and the attacks
/// they deal.
#[derive(Debug, Clone, Copy)]
pub struct ProjectileParams<'a> {
    bank: &'a Bank,
    prefers_enemies: bool,
}

pub fn is_bullet_param(doc: &ParamDoc) -> bool {
    matches!(doc.param().param_type.as_deref(), Some("BULLET_PARAM_ST" | "BULLET_PARAM"))
}

pub fn is_spell_param(doc: &ParamDoc) -> bool {
    matches!(doc.param().param_type.as_deref(), Some("MAGIC_PARAM_ST" | "SPELL_PARAM"))
}

/// The names of params differ in ASCII only.
fn by_name(doc: &ParamDoc) -> String {
    doc.name.to_ascii_uppercase()
}

impl<'a> ProjectileParams<'a> {
    /// `prefers_enemies` is for an attack ID that both the player and the enemies have.
    pub fn new(bank: &'a Bank, prefers_enemies: bool) -> Self {
        Self { bank, prefers_enemies }
    }

    /// With the preference of the settings. Fails while the params aren't loaded.
    pub fn of(project: &'a Project) -> Result<Self> {
        let settings = project.shared.get::<Settings>();
        let bank = &project.parts.get::<ParamBanks>()?.primary;
        Ok(Self::new(bank, settings.projectile_editor.ProjectileEditor_UseEnemyAttacks))
    }

    pub fn get(&self, name: &str) -> Option<&'a ParamDoc> {
        self.bank.get(name)
    }

    /// The params the editor can show: those of bullets, then those of spells.
    pub fn shown(&self) -> Vec<&'a ParamDoc> {
        let mut docs: Vec<_> = self.bank.docs().filter(|doc| is_bullet_param(doc) || is_spell_param(doc)).collect();
        docs.sort_by_cached_key(|doc| (is_spell_param(doc), by_name(doc)));
        docs
    }

    /// The param of the player's spells (`Magic` in most games).
    pub fn spells(&self) -> Option<&'a ParamDoc> {
        let is_players = |doc: &ParamDoc| ["Magic", "MagicParam", "SpellParam"].contains(&doc.name.as_str());
        let docs = self.bank.docs().filter(|doc| is_spell_param(doc));
        docs.min_by_key(|doc| (Reverse(is_players(doc)), by_name(doc)))
    }

    /// The param that a spell's bullets are in, as games can have several: the rest are for enemies and the like.
    pub fn bullets_of_spells(&self) -> Option<&'a ParamDoc> {
        self.get("Bullet").or_else(|| self.get("BulletParam"))
    }

    /// The params that attacks are looked for in, the preferred one first.
    pub fn attacks(&self) -> impl Iterator<Item = &'a ParamDoc> {
        let [player, enemies] = ATTACK_PARAMS;
        let names = if self.prefers_enemies { [enemies, player] } else { [player, enemies] };
        let bank = self.bank;
        names.into_iter().filter_map(|name| bank.get(name))
    }

    /// The attack row an ID refers to, with its param: the player's or the enemies' as preferred, or else the other.
    pub fn attack_row(&self, id: i32) -> Option<(&'a ParamDoc, ParamRow<'a>)> {
        self.attacks().find_map(|doc| Some((doc, ParamRow::with_id(doc, id)?)))
    }

    pub fn attack(&self, id: i32) -> Option<AttackDefinition> {
        self.attack_row(id).map(|(_, row)| AttackDefinition::of(row))
    }

    /// The bullet that a row describes, with its attack.
    pub fn bullet(&self, row: ParamRow) -> BulletDefinition {
        BulletDefinition::of(row, |id| self.attack(id))
    }

    /// Fires bullets of a param together, by ID.
    pub fn simulate(&self, bullets: &ParamDoc, roots: &[i32], settings: &SimulationSettings) -> SimulationResult {
        run(roots, |id| ParamRow::with_id(bullets, id).map(|row| self.bullet(row)), settings)
    }
}
