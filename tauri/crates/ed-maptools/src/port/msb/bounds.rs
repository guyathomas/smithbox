//! The target uses one GI box around the playable area. Prefer collision,
//! since meshes also contain scenery that can reach kilometres from the map.
use super::{
    super::{manifest::Manifest, stage::Stage},
    place::Placement,
};
use sb_contract::{AppError, Result};
use sb_io::Vector3;
use sb_msb::{er, nr, Entry, Param, Shape};
use sb_viewport::Transform;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub min: Vector3,
    pub max: Vector3,
}
impl Bounds {
    pub fn corners(self) -> [Vector3; 8] {
        std::array::from_fn(|i| {
            Vector3::new(
                if i & 1 == 0 { self.min.x } else { self.max.x },
                if i & 2 == 0 { self.min.y } else { self.max.y },
                if i & 4 == 0 { self.min.z } else { self.max.z },
            )
        })
    }
}
fn finite(v: Vector3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

impl Placement<'_> {
    pub fn bounds(&self, stage: &mut Stage) -> Result<Option<Bounds>> {
        let (kind, parts, numbers, boxes) = if self.collision.boxes.is_empty() {
            ("map piece", &self.source.pieces, &self.pieces.numbers, &self.pieces.bounds)
        } else {
            ("collision", &self.source.collisions, &self.collision.numbers, &self.collision.boxes)
        };
        let mut min = Vector3::splat(f32::MAX);
        let mut max = Vector3::splat(f32::MIN);
        let mut outliers = BTreeSet::new();
        let mut count = 0usize;
        let [x, y, z] = self.request.offset;
        for p in parts {
            let model = p.model.to_ascii_lowercase();
            let (Some(&(lo, hi)), Some(number)) = (boxes.get(&model), numbers.get(&model)) else {
                continue;
            };
            if !finite(lo) || !finite(hi) {
                return Err(AppError::invalid(format!("Invalid model bounds on {model}.")));
            }
            let size = (hi - lo) * p.scale;
            if size.x.abs().max(size.y.abs()).max(size.z.abs()) > 2000. {
                outliers.insert(number);
                continue;
            }
            // ErNrMapPort.Bounds and Ds3ErMapPort multiply by the rounded
            // conversion factor. Prefab placement uses Utils.DegToRadians.
            let rotation = p.rotation * (std::f32::consts::PI / 180.);
            let mut moved = Transform::from_euler(p.position + Vector3::new(x, y, z), rotation);
            moved.scale = p.scale;
            let matrix = moved.world_matrix();
            for corner in (Bounds { min: lo, max: hi }).corners() {
                let v = corner.transform(&matrix);
                if !finite(v) {
                    return Err(AppError::invalid(format!("Invalid world transform on {}.", p.name)));
                }
                min = min.min(v);
                max = max.max(v);
            }
            count += 1;
        }
        if !outliers.is_empty() {
            stage.notes.push(format!("Excluded {} models wider than 2000 m from the GI volume.", outliers.len()));
        }
        if count == 0 {
            stage.warnings.push("No finite ported geometry to size the GI volume or light shell.".into());
            return Ok(None);
        }
        stage.notes.push(format!("Sized the GI volume from {count} {kind} parts."));
        Ok(Some(Bounds { min: min - Vector3::splat(30.), max: max + Vector3::splat(30.) }))
    }
}

pub trait Environment: Entry {
    const KIND: &'static str;
    fn fit(&mut self, bounds: Bounds) -> Result<i16>;
}
macro_rules! env {
    ($game:ident,$kind:ident) => {
        impl Environment for $game::regions::Region {
            const KIND: &'static str = stringify!($kind);
            fn fit(&mut self, bounds: Bounds) -> Result<i16> {
                let $game::regions::RegionData::$kind(data) = &mut self.data else {
                    return Err(AppError::invalid("Invalid GI volume template."));
                };
                if data.env_map_number < 0 {
                    data.env_map_number = self.name.get(7..).and_then(|s| s.parse().ok()).ok_or_else(|| {
                        AppError::invalid(format!("Cannot determine the GI number from {}.", self.name))
                    })?;
                }
                let size = bounds.max - bounds.min;
                self.shape = Shape::Box { width: size.x, depth: size.z, height: size.y };
                let center = (bounds.min + bounds.max) / 2.;
                self.position = Vector3::new(center.x, bounds.min.y, center.z);
                self.rotation = Vector3::ZERO;
                Ok(data.env_map_number)
            }
        }
    };
}
env!(er, EnvironmentMapEffectBox);
env!(nr, EnvMapEffectBox);

#[test]
fn the_gi_box_matches_csharp_rounding_for_asymmetric_bounds() {
    use er::regions::Region;
    let mut region = Region::new_of(Region::KINDS.iter().position(|k| k.name == Region::KIND).unwrap());
    region.name = "Env_Box045".into();
    let min = Vector3::new(-471.875, 14., -120.1);
    let max = Vector3::new(121.1, 33., 128.9);
    region.fit(Bounds { min, max }).unwrap();
    // min + (max - min) / 2 rounds both coordinates differently here.
    assert_eq!(region.position, Vector3::new((min.x + max.x) / 2., min.y, (min.z + max.z) / 2.));
}

pub fn add<E: Environment>(
    regions: &mut Param<E>,
    original: &Param<E>,
    target: &str,
    bounds: Bounds,
    manifest: &mut Manifest,
    stage: &mut Stage,
) -> Result<()> {
    let key = format!("{target}|envbox").to_ascii_lowercase();
    let previous = manifest.models.get(&key);
    if previous.is_some_and(|n| {
        !n.strip_prefix("Env_Box").is_some_and(|s| s.len() == 3 && s.bytes().all(|b| b.is_ascii_digit()))
    }) {
        return Err(AppError::invalid("Invalid GI box name in the map port manifest."));
    }
    if let Some(name) = previous {
        regions.entries.retain(|r| r.kind().name != E::KIND || r.name() != name);
    }
    let mut largest = None;
    for r in original.of_kind(E::KIND).filter(|r| r.name().len() == 10) {
        if let Some(Shape::Box { width, depth, height }) = r.shape() {
            let volume = f64::from(*width) * f64::from(*depth) * f64::from(*height);
            if largest.is_none_or(|(v, _)| volume > v) {
                largest = Some((volume, r));
            }
        }
    }
    let Some((_, template)) = largest else {
        stage.warnings.push(format!("{target} has no vanilla GI box to copy."));
        return Ok(());
    };
    let names: BTreeSet<_> = regions.entries.iter().map(Entry::name).collect();
    let name = previous
        .filter(|n| !names.contains(n.as_str()))
        .cloned()
        .or_else(|| (0..1000).rev().map(|n| format!("Env_Box{n:03}")).find(|n| !names.contains(n.as_str())));
    let Some(name) = name else {
        stage.warnings.push(format!("No free GI box name in {target}."));
        return Ok(());
    };
    let mut region = template.clone();
    let id = region.fit(bounds)?;
    region.set_name(name.clone());
    // A GI template can itself have been linked to a vanilla part removed by Clear Target.
    for (path, _) in ed_map::entities::part_references(&region) {
        path.set(&mut region, sb_fields::Value::Null)?;
    }
    regions.entries.push(region);
    stage.notes.push(format!("Added {name} using GI volume {id} from {}.", template.name()));
    manifest.models.insert(key, name);
    Ok(())
}
