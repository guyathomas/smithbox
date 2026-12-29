//! Deformation operators work in triangle-local coordinates. Their first
//! two axes are edges. A normal can be unit length, a cross product, or its
//! reciprocal, so these transforms need a separate exponent per axis.
use sb_havok::{Items, Record, Value};
use sb_io::{Matrix4x4, Vector3, Vector4};

fn factors(k: [i32; 3], power: i32, s: f32) -> Vector3 {
    let [x, y, z] = k.map(|p| s.powf((power - p) as f32));
    Vector3::new(x, y, z)
}
fn apply(row: &mut Vector4, f: Vector3) {
    row.x *= f.x;
    row.y *= f.y;
    row.z *= f.z;
}

pub fn frame(m: &mut [Vector4; 4], k: [i32; 3], s: f32) {
    let axis = factors(k, 0, s);
    for row in &mut m[..3] {
        apply(row, axis);
    }
    apply(&mut m[3], factors(k, 1, s));
}

/// Infer the scaling convention from a frame for inspection. During a write
/// the operator flag is authoritative, including on degenerate triangles.
pub fn axis_powers(matrix: &[Vector4; 4]) -> Option<[i32; 3]> {
    let mut rows = *matrix;
    rows[3] = Vector4::new(0., 0., 0., 1.);
    for row in &mut rows[..3] {
        row.w = 0.;
    }
    let r = Matrix4x4::from_rows(rows).invert()?.rows().map(|v| v.xyz());
    if !(r[0].x + r[1].y + r[2].z).is_finite() {
        return None;
    }
    Some(std::array::from_fn(|i| {
        let len = r[i].length();
        if (len - 1.).abs() < 2e-3 {
            return 0;
        }
        let cross = r[(i + 1) % 3].cross(r[(i + 2) % 3]);
        if (r[i] - cross).length().min((r[i] + cross).length()) < 2e-3 * len {
            2
        } else {
            1
        }
    }))
}

fn records<'a>(object: &'a mut Record, name: &str) -> &'a mut [Record] {
    if let Some(Value::Array(a)) = object.get_mut(name) {
        if let Items::Records(items) = &mut a.items {
            return items;
        }
    }
    &mut []
}

fn matrices(record: &mut Record, name: &str, k: [i32; 3], s: f32) -> usize {
    let Some(Value::Array(a)) = record.get_mut(name) else { return 0 };
    let Items::Values(items) = &mut a.items else { return 0 };
    let mut changed = 0;
    for v in items {
        if let Value::Matrix4(m) = v {
            frame(m, k, s);
            changed += 1;
        }
    }
    changed
}

fn vectors(record: &mut Record, name: &str, f: Vector3) -> usize {
    match record.get_mut(name) {
        Some(Value::Vector4(v)) => {
            apply(v, f);
            1
        }
        Some(Value::Array(a)) => match &mut a.items {
            Items::Vector4(items) => {
                for v in &mut *items {
                    apply(v, f);
                }
                items.len()
            }
            Items::Records(items) => items.iter_mut().map(|r| super::packed_record(r, f)).sum(),
            _ => 0,
        },
        _ => 0,
    }
}

pub(super) fn operator(op: &mut Record, s: f32) -> usize {
    let ty = op.ty();
    let name = &*ty.identity;
    if !name.starts_with("hcl") || !name.ends_with("Operator") {
        return 0;
    }
    let mesh_mesh = name.contains("MeshMeshDeform");
    let bone_space = name.starts_with("hclBoneSpace");
    let flag = if matches!(name, "hclMeshBoneDeformOperator" | "hclSimpleMeshBoneDeformOperator") {
        1
    } else {
        op.int::<i32>("scaleNormalBehaviour").unwrap_or(1)
    };
    let k = [
        1,
        1,
        match flag {
            0 => 0,
            2 => -2,
            _ => 2,
        },
    ];
    let mut changed = matrices(op, "triangleFromMeshTransforms", k, s) + matrices(op, "localBoneTransforms", k, s);
    for pair in records(op, "triangleBonePairs") {
        if let Some(Value::Matrix4(m)) = pair.get_mut("localBoneTransform") {
            frame(m, k, s);
            changed += 1;
        }
    }
    let triangle_space = mesh_mesh && (bone_space || name == "hclMeshMeshDeformOperator");
    let position = if triangle_space { factors(k, 1, s) } else { Vector3::splat(s) };
    let direction = triangle_space.then(|| factors(k, 0, s));
    for pair in records(op, "triangleVertexPairs") {
        changed += vectors(pair, "localPosition", position);
        if let Some(dir) = direction {
            changed += vectors(pair, "localNormal", dir);
        }
    }
    let blocks = op
        .fields()
        .filter_map(|(name, value)| {
            let Value::Array(a) = value else {
                return None;
            };
            let Items::Records(items) = &a.items else {
                return None;
            };
            let ty = items.first()?.ty();
            ty.identity.rsplit("::").next()?.starts_with("LocalBlock").then_some(name)
        })
        .collect::<Vec<_>>();
    for name in blocks {
        for block in records(op, name) {
            changed += vectors(block, "localPosition", position);
            if let Some(dir) = direction {
                for field in ["localNormal", "localTangent", "localBiTangent"] {
                    changed += vectors(block, field, dir);
                }
            }
        }
    }
    changed
}
