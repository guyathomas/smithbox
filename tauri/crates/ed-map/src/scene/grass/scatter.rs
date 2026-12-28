//! GrassPlacement. System.Random's sequence and the name hash are part of the visible result.
//! Reserve points across faces of the same slot. Separate slots use independent sequences.
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use sb_contract::Result;
use sb_io::random::Random;
use sb_io::{Matrix4x4, Quaternion, Vector3};
use sb_mapfiles::grass::Grass;

use crate::scene::failed;

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(test, derive(serde::Deserialize), serde(rename_all = "PascalCase"))]
pub(super) struct GrassType {
    pub model_name: String,
    pub base_density: f32,
    pub normal_influence: f32,
    pub inclination_max: f32,
    pub inclination_jitter: f32,
    pub scale_base_min: f32,
    pub scale_base_max: f32,
    pub scale_height_min: f32,
    pub scale_height_max: f32,
    pub orientation_angle: f32,
    pub orientation_range: f32,
    pub spacing: f32,
}

type Cells = HashMap<[i64; 3], Vec<Vector3>>;

pub(super) fn seed(name: &str) -> i32 {
    name.encode_utf16().fold(17i32, |h, ch| h.wrapping_mul(31).wrapping_add(i32::from(ch)))
}

fn reserve(placed: &mut Cells, position: Vector3, spacing: f32) -> bool {
    // Leave room for both neighbours even on corrupt coordinates.
    let [x, y, z] =
        [position.x, position.y, position.z].map(|n| ((n / spacing).floor() as i64).clamp(i64::MIN + 1, i64::MAX - 1));
    for i in x - 1..=x + 1 {
        for j in y - 1..=y + 1 {
            for k in z - 1..=z + 1 {
                if let Some(cell) = placed.get(&[i, j, k]) {
                    if cell.iter().any(|other| position.distance_squared(*other) < spacing * spacing) {
                        return false;
                    }
                }
            }
        }
    }
    placed.entry([x, y, z]).or_default().push(position);
    true
}

fn radians(degrees: f32) -> f32 {
    degrees * PI / 180.0
}

impl GrassType {
    fn tilt(&self, normal: Vector3) -> Quaternion {
        let leaned = Vector3::UNIT_Y.lerp(normal, self.normal_influence / 100.0);
        let axis = Vector3::UNIT_Y.cross(leaned);
        if axis.length_squared() < 1e-8 {
            return Quaternion::IDENTITY;
        }
        let angle = axis.length().atan2(leaned.y).min(radians(self.inclination_max));
        Quaternion::from_axis_angle(axis.normalize(), angle)
    }

    fn transform(&self, position: Vector3, tilt: Quaternion, random: &mut Random) -> Matrix4x4 {
        let mut scale = |min: f32, max: f32| (min + (max - min) * random.next_f32()) / 100.0;
        let width = scale(self.scale_base_min, self.scale_base_max);
        let height = scale(self.scale_height_min, self.scale_height_max);
        let yaw = if self.orientation_angle < 0.0 {
            random.next_f32() * TAU
        } else {
            radians(self.orientation_angle + self.orientation_range.max(0.0) * (random.next_f32() * 2.0 - 1.0))
        };
        let axis = random.next_f32() * TAU;
        let jitter = Quaternion::from_axis_angle(
            Vector3::new(axis.cos(), 0.0, axis.sin()),
            radians(self.inclination_jitter * random.next_f32()),
        );
        Matrix4x4::from_scale(Vector3::new(width, height, width))
            * Matrix4x4::from_rotation_y(yaw)
            * Matrix4x4::from_quaternion(jitter * tilt)
            * Matrix4x4::from_translation(position)
    }

    pub fn scatter(
        &self,
        grass: &Grass,
        slot: usize,
        scale: f32,
        seed: i32,
        check: impl Fn() -> Result<()>,
    ) -> Result<Vec<Matrix4x4>> {
        let mut random = Random::new(seed.wrapping_add(slot as i32));
        let mut placed = Cells::new();
        let mut transforms = Vec::new();
        let vertex =
            |i: i32| grass.vertices.get(i as usize).ok_or_else(|| failed("Grass face vertex index is out of bounds"));
        if slot >= 6 {
            return Err(failed("Grass slot is out of bounds"));
        }
        // A single mesh submits one instance buffer. Reject implausible input before conversion to usize
        // or repeated allocations, including cases where almost every sample would be discarded.
        let mut attempts_left = 8_388_608usize;
        for (index, face) in grass.faces.iter().enumerate() {
            if index % 2048 == 0 {
                check()?;
            }
            let a = vertex(face.vertex_index_a)?;
            let b = vertex(face.vertex_index_b)?;
            let c = vertex(face.vertex_index_c)?;
            let [da, db, dc] = [a, b, c].map(|v| v.grass_densities[slot]);
            let maximum = da.max(db.max(dc));
            if maximum <= 0.0 {
                continue;
            }
            let cross = (b.position - a.position).cross(c.position - a.position);
            let area = cross.length() * 0.5;
            if area <= 0.0 {
                continue;
            }
            let mut normal = cross.normalize();
            if normal.dot(face.normal) < 0.0 {
                normal = -normal;
            }
            let tilt = self.tilt(normal);
            let expected = area * maximum * self.base_density * scale * 0.5;
            if !expected.is_finite() || expected > attempts_left as f32 {
                return Err(failed("Grass density exceeds the sampling budget"));
            }
            let count = expected as usize;
            let count = count + usize::from(random.next_f32() < expected - count as f32);
            attempts_left -= count;
            for i in 0..count {
                if i > 0 && i % 2048 == 0 {
                    check()?;
                }
                let root = random.next_f32().sqrt();
                let weight = random.next_f32();
                let (u, v, w) = (1.0 - root, root * (1.0 - weight), root * weight);
                if random.next_f32() * maximum > u * da + v * db + w * dc {
                    continue;
                }
                let position = a.position * u + b.position * v + c.position * w;
                if self.spacing > 0.0 && !reserve(&mut placed, position, self.spacing) {
                    continue;
                }
                if transforms.len() >= 1_048_576 {
                    return Err(failed("Grass instance buffer exceeds 64 MiB"));
                }
                transforms.push(self.transform(position, tilt, &mut random));
            }
        }
        Ok(transforms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_io::SoulsFile;
    use sb_mapfiles::grass::{Face, Vertex};
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Sample {
        grass: GrassType,
        density: f32,
        transforms: Vec<serde_json::Value>,
    }
    #[derive(Deserialize)]
    struct Fixture {
        name: String,
        slot: usize,
        samples: Vec<Sample>,
    }
    fn fixture() -> (Fixture, Grass) {
        (
            serde_json::from_str(include_str!("../../../tests/fixtures/scene/scatter.json")).unwrap(),
            Grass::from_bytes(include_bytes!("../../../tests/fixtures/scene/scatter.grass")).unwrap(),
        )
    }

    #[test]
    fn all_instances_match_the_csharp_scatter_in_order() {
        let (f, patch) = fixture();
        for sample in f.samples {
            let actual = sample.grass.scatter(&patch, f.slot, sample.density, seed(&f.name), || Ok(())).unwrap();
            assert_eq!(actual.len(), sample.transforms.len());
            for (i, (matrix, expected)) in actual.iter().zip(&sample.transforms).enumerate() {
                for (r, row) in matrix.rows().iter().enumerate() {
                    for (c, value) in [row.x, row.y, row.z, row.w].iter().enumerate() {
                        let key = format!("M{}{}", r + 1, c + 1);
                        let want = expected[&key].as_f64().unwrap() as f32;
                        assert!((value - want).abs() < 1e-5, "{i} {key}: {value} != {want}");
                    }
                }
            }
        }
    }

    #[test]
    fn random_patches_match_the_csharp_scatter() {
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Case {
            points: Vec<[f32; 3]>,
            densities: Vec<[f32; 6]>,
            faces: Vec<[i32; 3]>,
            normals: Vec<[f32; 3]>,
            r#type: [f32; 11],
            slot: usize,
            density: f32,
            seed: i32,
            places: Vec<[f32; 16]>,
        }

        let cases: Vec<Case> =
            serde_json::from_str(include_str!("../../../tests/fixtures/dressing/grass.json")).unwrap();
        assert_eq!(cases.len(), 24);
        let mut total = 0;
        for (round, case) in cases.into_iter().enumerate() {
            let to_vector = |[x, y, z]: [f32; 3]| Vector3::new(x, y, z);
            assert_eq!(case.points.len(), case.densities.len());
            assert_eq!(case.faces.len(), case.normals.len());
            let vertices = case
                .points
                .into_iter()
                .zip(case.densities)
                .map(|(point, grass_densities)| Vertex { position: to_vector(point), grass_densities })
                .collect();
            let faces = case
                .faces
                .into_iter()
                .zip(case.normals)
                .map(|([a, b, c], normal)| Face {
                    vertex_index_a: a,
                    vertex_index_b: b,
                    vertex_index_c: c,
                    normal: to_vector(normal),
                })
                .collect();
            let patch = Grass { vertices, faces, ..Grass::default() };
            let t = case.r#type;
            let kind = GrassType {
                model_name: "AEG001_001".to_owned(),
                base_density: t[0],
                normal_influence: t[1],
                inclination_max: t[2],
                inclination_jitter: t[3],
                scale_base_min: t[4],
                scale_base_max: t[5],
                scale_height_min: t[6],
                scale_height_max: t[7],
                orientation_angle: t[8],
                orientation_range: t[9],
                spacing: t[10],
            };
            // The fixture records the final seed passed to C# Scatter. Here the slot is added in scatter itself.
            let seed = case.seed.wrapping_sub(case.slot as i32);
            let actual = kind.scatter(&patch, case.slot, case.density, seed, || Ok(())).unwrap();
            assert_eq!(actual.len(), case.places.len(), "case {round}");
            total += actual.len();
            for (i, (matrix, expected)) in actual.iter().zip(case.places).enumerate() {
                let values = matrix.rows().into_iter().flat_map(|row| [row.x, row.y, row.z, row.w]);
                for (at, (value, want)) in values.zip(expected).enumerate() {
                    assert!(
                        (value - want).abs() <= 1e-5 * want.abs().max(1.0),
                        "case {round} transform {i} component {at}: {value} != {want}"
                    );
                }
            }
        }
        assert_eq!(total, 335);
    }

    #[test]
    fn malformed_patch_and_density_do_not_start_unbounded_work() {
        let (f, mut patch) = fixture();
        let scatter = |patch: &Grass, density| f.samples[0].grass.scatter(patch, f.slot, density, 1, || Ok(()));
        assert!(scatter(&patch, 0.0).unwrap().is_empty());
        assert!(scatter(&patch, f32::MAX).is_err());
        patch.faces[0].vertex_index_a = -1;
        assert!(scatter(&patch, 1.0).is_err());
    }
}
