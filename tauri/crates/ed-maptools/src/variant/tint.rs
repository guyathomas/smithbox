//! Tint only the colour parameters on a material the selected variant
//! actually forked. The host history owns the step and the Material Editor
//! owns the document and its save.
use super::{bank::kind, lineage, HostView};
use ed_material::{
    bank::MaterialBank,
    edit::EditMaterials,
    material::{Change, EntryField, EntryList, Field, FieldValue, Value},
};
use sb_contract::{AppError, DocId, Project, Result};
use sb_edit::Edit;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub(super) struct Tint {
    pub material: String,
    file: u32,
    doc: DocId,
    version: u32,
    index: usize,
    pub name: String,
    pub values: Vec<f32>,
}

pub(super) fn available(p: &Project, variant: String) -> Result<Vec<Tint>> {
    let mut result = Vec::new();
    let Ok(bank) = p.parts.get::<MaterialBank>() else { return Ok(result) };
    let family = lineage::family(p, variant)?;
    let Some(record) = family.record else { return Ok(result) };
    for name in record.materials.values() {
        let Some(file) = bank.file_named(kind(family.layout), name) else { continue };
        let (binder, _, material) = bank.material(file)?;
        let doc = binder.doc;
        let Some(version) = p.documents().version(doc) else { continue };
        for (index, param) in material.list(EntryList::Params).enumerate() {
            let Some(Value::Floats(values)) = param.value() else { continue };
            if !(3..=5).contains(&values.len())
                || !ed_material::props::is_color(param.name())
                || !values.iter().all(|v| v.is_finite())
            {
                continue;
            }
            result.push(Tint {
                material: name.clone(),
                file,
                doc,
                version,
                index,
                name: param.name().to_owned(),
                values,
            });
        }
    }
    Ok(result)
}

#[derive(Deserialize, TS)]
pub(super) struct EditTint {
    pub host: HostView,
    pub variant: String,
    pub tint: Tint,
    pub values: Vec<f32>,
}
pub(super) fn edit(p: &mut Project, args: EditTint) -> Result<()> {
    let history = args.host.history(p)?;
    p.take_back()?;
    let tint = args.tint;
    if !available(p, args.variant)?.contains(&tint) {
        return Err(AppError::conflict("This colour has changed"));
    }
    if args.values.len() != tint.values.len().min(4) || !args.values.iter().all(|v| v.is_finite()) {
        return Err(AppError::invalid("Expected RGB or RGBA"));
    }
    let mut next = tint.values.clone();
    next[..args.values.len()].copy_from_slice(&args.values);
    if next == tint.values {
        return Ok(());
    }
    let field = Field::Entry(EntryList::Params, tint.index, EntryField::Value);
    let change = Change::Set(field, FieldValue::Value(Value::Floats(next)));
    let title = format!("Tint {} in {}", tint.name, tint.material);
    if let Some(step) = EditMaterials::of(title, tint.file, vec![change]) {
        p.execute(history, Box::new(step))?;
    }
    Ok(())
}
