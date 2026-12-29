//! Floor-determined effects (TimeActFloorEffects.cs). A missing column
//! falls back to XYYZZZ. A present column set to zero explicitly disables
//! the effect, even on games with the numbered fallback.
use ed_param::bank::{Bank, ParamBanks, ParamDoc};
use ed_projectile::projectile_sim::ParamRow;
use sb_contract::{DocId, Project};

#[derive(Clone, Default)]
pub struct Floors {
    foot: Option<ParamDoc>,
    hit: Option<ParamDoc>,
}

impl Floors {
    pub fn of(project: &Project) -> Self {
        project.parts.get::<ParamBanks>().map_or_else(|_| Self::default(), |banks| Self::from_bank(&banks.primary))
    }

    fn from_bank(bank: &Bank) -> Self {
        Self { foot: bank.get("FootSfxParam").cloned(), hit: bank.get("HitMtrlParam").cloned() }
    }

    pub fn versions(&self) -> Vec<(DocId, u64)> {
        self.foot.iter().chain(&self.hit).map(|doc| (doc.id, doc.changes())).collect()
    }

    /// In row order, including rows without names.
    pub fn materials(&self) -> Vec<(i32, String)> {
        self.hit
            .iter()
            .flat_map(|doc| doc.param().rows())
            .map(|row| (row.id, row.name.clone().unwrap_or_default()))
            .collect()
    }

    pub fn resolve(&self, id: i32, material: i32) -> Option<i32> {
        if id < 0 || material < 0 {
            return None;
        }
        let family = id / 1000;
        let kind = id % 1000;
        if family == 0 {
            if let Some(row) = self.foot.as_ref().and_then(|doc| ParamRow::with_id(doc, material)) {
                let field = format!("sfxId_{kind:02}");
                if row.has(&field) {
                    let mapped = row.int(0, &[&field]);
                    return (mapped > 0).then_some(mapped);
                }
            }
        }
        family.max(1).checked_mul(100_000)?.checked_add(material.checked_mul(1000)?)?.checked_add(kind)
    }
}

pub fn resolve(project: &Project, id: i32, material: i32) -> Option<i32> {
    Floors::of(project).resolve(id, material)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_params::{Param, ParamDef};
    use std::sync::Arc;

    fn table(name: &str) -> Param {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../src/Smithbox.Data/Assets/PARAM/ER/Defs")
            .join(format!("{name}.xml"));
        let def = ParamDef::from_xml(&std::fs::read(path).unwrap(), true).unwrap();
        Param::from_paramdef(Arc::new(def), false, u64::MAX).unwrap()
    }

    #[test]
    fn mapped_footstep_silence_and_numbered_families() {
        let mut foot = table("FootSfxParam");
        foot.add_row(foot.new_row(3, None)).unwrap();
        for (field, value) in [("sfxId_00", "101001"), ("sfxId_01", "0")] {
            let column = *foot.column(field).unwrap();
            foot.set_value(0, &column, &column.parse_value(value).unwrap()).unwrap();
        }
        let mut materials = table("HitMtrlParam");
        materials.add_row(materials.new_row(3, Some("Sand".into()))).unwrap();
        materials.add_row(materials.new_row(4, None)).unwrap();
        let bank = Bank::of_params([("FootSfxParam".into(), foot), ("HitMtrlParam".into(), materials)]);
        let floors = Floors::from_bank(&bank);
        assert_eq!(floors.materials(), [(3, "Sand".to_owned()), (4, String::new())]);
        assert_eq!(floors.resolve(0, 3), Some(101001));
        assert_eq!(floors.resolve(1, 3), None);
        assert_eq!(floors.resolve(1, 4), Some(104001));
        assert_eq!(floors.resolve(999, 3), Some(103999));
        assert_eq!(floors.resolve(3100, 3), Some(303100));
        assert_eq!(floors.resolve(3100, -1), None);
        assert_eq!(floors.resolve(-1, 3), None);
        assert_eq!(floors.resolve(i32::MAX, i32::MAX), None);
    }
}
