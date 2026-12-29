//! A manifest allocation identifies a model, not the contents of its param row.
use super::{Manifest, PARAM};
use sb_contract::{AppError, Result};
use sb_params::{DetachedRow, Param};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

fn digest(row: &DetachedRow) -> String {
    let mut hash = Sha256::new();
    hash.update(row.id.to_le_bytes());
    hash.update((row.data.len() as u64).to_le_bytes());
    hash.update(&row.data);
    hash.update(row.name.as_deref().unwrap_or_default());
    super::super::game::hex_digest(&hash.finalize())
}

pub(super) fn changes(
    target: &Param,
    rows: Vec<DetachedRow>,
    manifest: &mut Manifest,
    keep_revisions: bool,
) -> Result<Vec<DetachedRow>> {
    let mut indices = BTreeMap::new();
    for (index, row) in target.rows().iter().enumerate() {
        indices.entry(row.id).and_modify(|entry| *entry = None).or_insert(Some(index));
    }
    let mut result = Vec::new();
    let mut recorded = BTreeMap::new();
    for row in rows {
        let id = row.id;
        let next = digest(&row);
        // The map manifest is published immediately but the param is saved later.
        // Remember each pending version for Undo, and the persisted one for a
        // reopen. Only a clean document without history can start afresh.
        let known = manifest.row_digests.get(&id);
        let mut revisions = known.filter(|_| keep_revisions).cloned().unwrap_or_default();
        revisions.insert(next.clone());
        let revisions = recorded.entry(id).or_insert(revisions);
        if let Some(index) = indices.get(&id) {
            let index = index.ok_or_else(|| {
                AppError::conflict(format!(
                    "More than one {PARAM} row has ID {id}. Resolve the duplicate before porting."
                ))
            })?;
            let current = digest(&target.copy_row(index)?);
            if current == next {
                continue;
            }
            if !known.is_some_and(|values| values.contains(&current)) {
                return Err(AppError::conflict(format!(
                    "Cannot verify {PARAM} row {id} against a previous port. Back up your changes and move or restore the row before porting."
                )));
            }
            revisions.insert(current);
        }
        result.push(row);
    }
    manifest.row_digests.extend(recorded);
    Ok(result)
}
