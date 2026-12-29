//! ModelMaskToggler.cs uses fields in declaration order, including games in which their names
//! have different suffixes. Missing, unnumbered and out of range materials are distinct.
use sb_contract::{AppError, Project, ProjectType, Result};
use sb_project::project_model::ProjectModel;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::composition::{Characters, FieldRow};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, TS)]
pub struct MaskChoice {
    pub index: u32,
    pub id: i32,
}

#[derive(Debug, Serialize, TS)]
pub struct MaskRow {
    choice: MaskChoice,
    name: String,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase", tag = "kind", content = "rows")]
pub enum MaskRows {
    Unsupported,
    Missing,
    Rows(Vec<MaskRow>),
}

fn applies(model: &str, row: i32) -> bool {
    let Some(npc) = model.get(1..5) else { return false };
    row.to_string().starts_with(npc)
}

fn supported(project: &Project) -> Result<bool> {
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    Ok(!matches!(game, ProjectType::DS2 | ProjectType::DS2S))
}

impl MaskRows {
    pub fn of(project: &Project, model: &str) -> Result<Self> {
        if !supported(project)? {
            return Ok(Self::Unsupported);
        }
        let characters = Characters::of(project)?;
        let Some(doc) = characters.param("NpcParam") else { return Ok(Self::Missing) };
        let rows = FieldRow::all(doc.param())
            .enumerate()
            .filter(|(_, row)| applies(model, row.id()))
            .map(|(index, row)| MaskRow {
                choice: MaskChoice { index: index as u32, id: row.id() },
                name: row.name().unwrap_or_default().to_owned(),
            })
            .collect();
        Ok(Self::Rows(rows))
    }
}

impl MaskChoice {
    pub fn masks(self, project: &Project, model: &str) -> Result<Vec<bool>> {
        if !supported(project)? || !applies(model, self.id) {
            return Err(AppError::invalid("The selected mask does not apply to this model"));
        }
        let row = Characters::of(project)?
            .param("NpcParam")
            .and_then(|doc| FieldRow::new(doc.param(), self.index as usize))
            .filter(|row| row.id() == self.id)
            .ok_or_else(|| AppError::conflict("The NpcParam row has changed"))?;
        Ok(row.ints().filter(|(field, _)| field.contains("modelDispMask")).map(|(_, value)| value != 0).collect())
    }
}

/// A mesh without a material is hidden. An unmasked material stays visible for every mask.
pub fn mask_visibility(material: Option<&str>, masks: &[bool]) -> bool {
    let Some(name) = material else { return false };
    for (start, _) in name.match_indices('#') {
        let rest = &name[start + 1..];
        let Some((number, _)) = rest.split_once('#') else { break };
        if !number.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if number.is_empty() {
            return true;
        }
        return number.parse::<usize>().ok().and_then(|id| masks.get(id)).copied().unwrap_or(false);
    }
    true
}

#[test]
fn model_mask_number_matches_the_first_numeric_material_tag() {
    assert!(applies("c2041_0", 20410200));
    assert!(!applies("c204", 20410000));
    assert!(!applies("c2041", 120410000));
    let masks = [true, false];
    assert!(mask_visibility(Some("root#00#bone"), &masks));
    assert!(!mask_visibility(Some("root#1#bone"), &masks));
    assert!(!mask_visibility(Some("cloth#part#01#details#00#"), &masks));
    assert!(!mask_visibility(Some("#100#"), &masks));
    assert!(mask_visibility(Some("plate#"), &masks));
    assert!(mask_visibility(Some("plate##"), &masks));
    assert!(!mask_visibility(None, &masks));
}
