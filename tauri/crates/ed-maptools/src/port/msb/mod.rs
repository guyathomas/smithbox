pub mod bounds;
pub mod clear;
mod ownership;
pub mod place;
pub mod shell;
pub mod source;

use super::{game::Game, manifest::Manifest, stage::Stage};
use clear::Cleanup;
use place::{Placed, Placement};
use sb_contract::{AppError, Result, TaskContext};
use sb_maps::read::MapFile;
use sb_msb::{Entry, Msb, Param};
use std::collections::{BTreeMap, BTreeSet};

fn verify<P: Entry, M: Entry>(
    parts: &Param<P>,
    models: &Param<M>,
    players: usize,
    placed: &Placed,
    cleanup: &Cleanup,
    instance: impl Fn(&P) -> i32,
) -> Result<()> {
    if parts.of_kind("Player").count() != players {
        return Err(AppError::invalid("The number of player starts changed while porting."));
    }
    let mut names = BTreeSet::new();
    let mut instances = BTreeSet::new();
    let mut counts = BTreeMap::new();
    let mut found = BTreeSet::new();
    for model in &models.entries {
        let key = model.name().to_ascii_lowercase();
        if placed.models.contains(&key) && !found.insert(key) {
            return Err(AppError::invalid(format!("Duplicate port model {}.", model.name())));
        }
    }
    if placed.models != found {
        return Err(AppError::invalid("Missing port models in the saved map."));
    }
    for p in &parts.entries {
        if !names.insert(p.name()) {
            return Err(AppError::invalid(format!("Duplicate part {}.", p.name())));
        }
        let Some(key) = p.model_name().map(str::to_ascii_lowercase) else {
            continue;
        };
        if !placed.models.contains(&key) {
            continue;
        }
        if super::game::instance(p.name()) != Some(instance(p)) || !instances.insert((key, instance(p))) {
            return Err(AppError::invalid(format!("Invalid instance number on {}.", p.name())));
        }
        *counts.entry(p.kind().name).or_insert(0usize) += 1;
    }
    if placed.counts.iter().any(|(k, v)| counts.get(k).copied().unwrap_or(0) != *v) {
        return Err(AppError::invalid("The placement counts changed during MSB readback."));
    }
    cleanup.check(parts.entries.iter().filter_map(Entry::model_name))
}

pub(super) struct Destination {
    vanilla: MapFile,
    current: MapFile,
}

impl Destination {
    pub(super) fn read(output: &mut Game, target: &str) -> Result<Self> {
        let path = output.msb_path(target);
        let original =
            output.original(&path)?.ok_or_else(|| AppError::not_found(format!("No vanilla map for {target}.")))?;
        let vanilla = MapFile::read(output.kind, &original, &output.options)?;
        let current = match output.project(&path)? {
            Some(bytes) => MapFile::read(output.kind, &bytes, &output.options)?,
            None => vanilla.clone(),
        };
        let models = current.models();
        output
            .occupied_models
            .extend((0..models.len()).filter_map(|i| models.entry(i)).map(|entry| entry.name().to_ascii_lowercase()));
        Ok(Self { vanilla, current })
    }
}

impl Placement<'_> {
    pub(super) fn write(
        &self,
        cx: &TaskContext,
        output: &Game,
        manifest: &mut Manifest,
        stage: &mut Stage,
        destination: Destination,
    ) -> Result<()> {
        cx.check()?;
        let target = &self.request.target_map;
        let path = output.msb_path(target);
        let Destination { vanilla, current: mut map } = destination;
        let players = match &map {
            MapFile::ER(m) => m.parts.of_kind("Player").count(),
            MapFile::NR(m) => m.parts.of_kind("Player").count(),
            _ => return Err(AppError::invalid("Unsupported target map.")),
        };
        let mut cleanup = Cleanup::new(self.request, self.pair, manifest, self.pieces, self.collision, self.assets);
        let ownership = ownership::Review::before(target, &map, &cleanup, manifest)?;
        cleanup.run(self.request, manifest, stage, &mut map, &vanilla)?;
        let volume = self.bounds(stage)?;
        macro_rules! place {
            ($m:expr,$original:expr) => {{
                let placed = self.add(cx, output, &vanilla, stage, &mut $m.parts, &mut $m.models)?;
                check_clear(self.request.clear_target || ownership.replacing, &placed)?;
                if let Some(bounds) = volume {
                    bounds::add(&mut $m.regions, &$original.regions, target, bounds, manifest, stage)?;
                }
                placed
            }};
        }
        let placed = match (&mut map, &vanilla) {
            (MapFile::ER(m), MapFile::ER(original)) => {
                let mut placed = place!(m, original);
                if let Some(bounds) = volume.filter(|_| self.request.light_shell) {
                    if let Some(model) = shell::add(cx, output, m, target, bounds, manifest, stage)? {
                        cleanup.active.insert(model.clone());
                        placed.models.insert(model);
                        *placed.counts.entry("MapPiece").or_default() += 1;
                    }
                }
                placed
            }
            (MapFile::NR(m), MapFile::NR(original)) => place!(m, original),
            _ => return Err(AppError::invalid("Unsupported target map.")),
        };
        if let Some(r) = map.missing_references()?.first() {
            return Err(AppError::invalid(format!("A reference is missing from {target}: {r:?}")));
        }
        cx.check()?;
        let bytes = output.pack(cx, map.to_bytes()?, map.compression())?;
        let saved = MapFile::read(output.kind, &bytes, &output.options)?;
        match &saved {
            MapFile::ER(m) => verify(&m.parts, &m.models, players, &placed, &cleanup, |p| p.instance_id)?,
            MapFile::NR(m) => verify(&m.parts, &m.models, players, &placed, &cleanup, |p| p.instance_id)?,
            _ => return Err(AppError::invalid("Unsupported target map.")),
        }
        ownership.record(&saved, &cleanup, manifest)?;
        stage.put(output, &path, bytes)
    }
}

// A converted model without a usable MSB donor cannot replace a placement.
// Check the parts themselves before creating any auxiliary light shell.
fn check_clear(clear: bool, placed: &Placed) -> Result<()> {
    if clear && placed.counts.values().all(|&n| n == 0) {
        return Err(AppError::refused("No source placements fit the target. The target map was left intact."));
    }
    Ok(())
}

#[test]
fn a_model_without_a_part_is_not_enough_to_clear_the_map() {
    let mut placed = Placed::default();
    placed.models.insert("aeg900_100".into());
    placed.counts.insert("MapPiece", 0);
    assert!(check_clear(true, &placed).is_err());
    assert!(check_clear(false, &placed).is_ok());
    placed.counts.insert("Asset", 1);
    assert!(check_clear(true, &placed).is_ok());
}
