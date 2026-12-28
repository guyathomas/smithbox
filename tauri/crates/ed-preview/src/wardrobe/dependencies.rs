//! Revision keys for live equipment. A hand can move even when the weapon's model name has
//! stayed the same, so include the placement table as well as the init and equipment rows.
use ed_param::bank::ParamBanks;
use sb_contract::{DocId, Project};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dependencies {
    pub costume: Vec<(DocId, u64)>,
    pub masks: Option<(DocId, u64)>,
}

impl Dependencies {
    pub fn of(project: &Project, costume: bool, masks: bool) -> Self {
        let Ok(banks) = project.parts.get::<ParamBanks>() else { return Self::default() };
        let version = |name: &str| banks.primary.get(name).map(|doc| (doc.id, doc.changes()));
        let costume = if costume {
            ["CharaInitParam", "EquipParamProtector", "EquipParamWeapon", "WepAbsorpPosParam"]
                .into_iter()
                .filter_map(version)
                .collect()
        } else {
            Vec::new()
        };
        let masks = if masks { version("NpcParam") } else { None };
        Self { costume, masks }
    }

    pub fn docs(&self) -> impl Iterator<Item = DocId> + '_ {
        self.costume.iter().chain(self.masks.iter()).map(|&(id, _)| id)
    }
}
