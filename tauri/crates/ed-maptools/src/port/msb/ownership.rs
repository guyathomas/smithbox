//! A user can add placements of a model allocated by a previous port. Compare
//! the affected entries with the last MSB readback before removing anything.
use super::{Cleanup, Manifest};
use ed_map::entities::part_references;
use sb_contract::{AppError, Result};
use sb_maps::read::MapFile;
use sb_msb::{MsbEntry, MsbParam};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

fn entries(list: &dyn MsbParam) -> impl Iterator<Item = &dyn MsbEntry> {
    (0..list.len()).filter_map(move |i| list.entry(i))
}

fn digest(map: &MapFile, cleanup: &Cleanup, environment: Option<&str>) -> Result<Option<String>> {
    let mut rows = Vec::<[u8; 32]>::new();
    let mut add = |entry: &dyn MsbEntry| -> Result<()> {
        let data = sb_fields::snapshot(entry);
        let bytes = serde_json::to_vec(&(&data.ty.name, data.fields))
            .map_err(|error| AppError::invalid(format!("Cannot compare {}: {error}", entry.name())))?;
        rows.push(Sha256::digest(bytes).into());
        Ok(())
    };
    for model in entries(map.models()).filter(|model| cleanup.owns(model.name())) {
        add(model)?;
    }
    let mut parts = BTreeSet::new();
    for part in entries(map.parts()) {
        if sb_fields::get(part, "ModelName")?.as_str().is_some_and(|name| cleanup.owns(name)) {
            add(part)?;
            parts.insert(part.name().to_lowercase());
        }
    }
    if let Some(name) = environment {
        for region in entries(map.regions()).filter(|region| {
            matches!(region.kind().name, "EnvironmentMapEffectBox" | "EnvMapEffectBox") && region.name() == name
        }) {
            add(region)?;
        }
    }
    // Cleanup would also drop events and unset fields on entries it doesn't own.
    if !parts.is_empty() {
        for entry in entries(map.events()).chain(entries(map.regions())).chain(entries(map.parts())) {
            for (_, name) in part_references(entry) {
                if parts.contains(&name.to_lowercase()) {
                    return Err(AppError::conflict(format!(
                        "{} refers to the ported part {name}. Move this reference before repeating the port.",
                        entry.name()
                    )));
                }
            }
        }
    }
    if rows.is_empty() {
        return Ok(None);
    }
    // Saving the map may reorder its entries without changing the placement.
    rows.sort_unstable();
    let mut hash = Sha256::new();
    for row in rows {
        hash.update(row);
    }
    Ok(Some(crate::port::game::hex_digest(&hash.finalize())))
}

pub(super) struct Review<'a> {
    target: &'a str,
    legacy: Option<String>,
    pub replacing: bool,
}

impl<'a> Review<'a> {
    pub fn before(target: &'a str, map: &MapFile, cleanup: &Cleanup, manifest: &Manifest) -> Result<Self> {
        let current = digest(map, cleanup, manifest.models.get(&format!("{target}|envbox")).map(String::as_str))?;
        let replacing = current.is_some();
        let legacy = match manifest.placement_digests.get(target) {
            Some(saved) if Some(saved) != current.as_ref() => {
                return Err(AppError::conflict(format!(
                    "Ported models or placements in {target} have changed. Preserve those edits before repeating the port."
                )));
            }
            Some(_) => None,
            None => current,
        };
        Ok(Self { target, legacy, replacing })
    }

    pub fn record(self, saved: &MapFile, cleanup: &Cleanup, manifest: &mut Manifest) -> Result<()> {
        let target = self.target;
        let next = digest(saved, cleanup, manifest.models.get(&format!("{target}|envbox")).map(String::as_str))?;
        // A C# manifest has model numbers but no placement history. Only
        // adopt those placements when regeneration reproduces them exactly.
        if self.legacy.is_some() && self.legacy != next {
            return Err(AppError::conflict(format!(
                "The older manifest cannot verify the existing placements in {target}. Repeat the original port settings first."
            )));
        }
        if let Some(hash) = next {
            manifest.placement_digests.insert(target.to_owned(), hash);
        } else {
            manifest.placement_digests.remove(target);
        }
        Ok(())
    }
}
