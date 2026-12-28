//! Equipment and mask choices shared by the editors that can preview characters.
mod clothes;
mod dependencies;
mod masks;

use sb_contract::{AppError, Project, Registry, Result};
use sb_project::project_model::{AliasType, ProjectModel};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::composition::{Appearance, Characters, FieldRow, Loadout, Sex, Slot};
pub use clothes::Clothes;
pub use dependencies::Dependencies;
pub use masks::{mask_visibility, MaskChoice, MaskRows};

/// Preserve both tabs when a user switches between them. The six entries are in Slot::ALL order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Dressing {
    pub row: Option<i32>,
    pub individual: bool,
    pub female: bool,
    pub parts: [Option<String>; 6],
}

impl Dressing {
    pub fn is_bare(&self) -> bool {
        if self.individual {
            self.parts.iter().all(Option::is_none)
        } else {
            self.row.is_none_or(|id| id < 0)
        }
    }

    /// Existing choices may be out of date after a project reload. Resolve those like the editor's
    /// default. When the user submits a new selection, first check it with validate.
    pub fn resolve(&self, characters: &Characters<'_>, sex: Option<Sex>) -> Appearance {
        if !self.individual {
            return characters.of_row(self.row.unwrap_or(-1), sex);
        }
        let sex = sex.unwrap_or(if self.female { Sex::Female } else { Sex::Male });
        let parts = Slot::ALL
            .into_iter()
            .zip(&self.parts)
            .filter_map(|(slot, name)| Some((slot, name.as_ref()?.to_ascii_lowercase())))
            .collect();
        characters.of_loadout(&Loadout { sex, parts })
    }

    pub fn validate(&self, characters: &Characters<'_>) -> Result<()> {
        if !self.individual {
            if self.row.is_some_and(|id| id >= 0 && characters.row("CharaInitParam", id).is_none()) {
                return Err(AppError::conflict("The selected CharaInitParam row is no longer available"));
            }
            return Ok(());
        }
        for (slot, name) in Slot::ALL.into_iter().zip(&self.parts) {
            if let Some(name) = name {
                if !characters.slot_models(slot).iter().any(|part| part.eq_ignore_ascii_case(name)) {
                    return Err(AppError::conflict("The selected model is not available in this slot"));
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Serialize, TS)]
pub struct NamedPart {
    name: String,
    alias: String,
}

impl NamedPart {
    fn of(model: &ProjectModel, name: &str) -> Self {
        let alias = model.aliases.find(AliasType::Parts, name).map(|item| item.name.clone()).unwrap_or_default();
        Self { name: name.to_owned(), alias }
    }
}

pub fn describe(project: &Project, appearance: &Appearance) -> Result<Vec<NamedPart>> {
    let model = project.parts.get::<ProjectModel>()?;
    Ok(appearance.parts.iter().map(|part| NamedPart::of(model, &part.name)).collect())
}

#[derive(Debug, Serialize, TS)]
struct InitRow {
    id: i32,
    name: String,
}

#[derive(Debug, Serialize, TS)]
struct WardrobeOptions {
    rows: Option<Vec<InitRow>>,
    slots: [Vec<NamedPart>; 6],
}

fn options(project: &Project, (): ()) -> Result<WardrobeOptions> {
    let characters = Characters::of(project)?;
    let model = project.parts.get::<ProjectModel>()?;
    let rows = characters.param("CharaInitParam").map(|param| {
        FieldRow::all(param.param())
            .map(|row| InitRow { id: row.id(), name: row.name().unwrap_or_default().to_owned() })
            .collect()
    });
    let slots =
        Slot::ALL.map(|slot| characters.slot_models(slot).iter().map(|name| NamedPart::of(model, name)).collect());
    Ok(WardrobeOptions { rows, slots })
}

pub fn register(r: &mut Registry) {
    r.query("preview/wardrobe/options", options);
    r.query("preview/wardrobe/appearance", |project, choices: Dressing| {
        let characters = Characters::of(project)?;
        choices.validate(&characters)?;
        describe(project, &choices.resolve(&characters, None))
    });
    r.query("preview/wardrobe/masks", |project, model: String| MaskRows::of(project, &model));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bindings() {
        sb_contract::bindings::assert_bindings("ed-preview/wardrobe", register);
    }

    #[test]
    fn empty_slots_and_rows_are_independent() {
        let mut choices = Dressing::default();
        assert!(choices.is_bare());
        choices.row = Some(1);
        assert!(!choices.is_bare());
        choices.individual = true;
        assert!(choices.is_bare());
        choices.parts[3] = Some("lg_f_6100".into());
        assert!(!choices.is_bare());
        choices.row = None;
        assert!(!choices.is_bare());
        choices.individual = false;
        assert!(choices.is_bare());
    }
}
