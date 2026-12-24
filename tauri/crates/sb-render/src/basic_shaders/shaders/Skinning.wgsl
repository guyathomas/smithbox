// The bones of an animated mesh. The buffer holds matrices of 4 rows, and for weighted meshes 1 row for each vertex: four
// bones as 16-bit numbers, then their weights as bytes. The two are never in one slot, so either is read as rows.

@group(6) @binding(0) var<storage, read> boneRows: array<vec4<u32>>;

// Meshes whose static vertices also belong to a bone each
@id(50) override normalWBoneTransform: bool = false;

const IDENTITY: mat4x4<f32> = mat4x4<f32>(1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0);

// Out of date instances can ask for any bone
fn ReadBone(index: u32) -> mat4x4<f32> {
    if index >= arrayLength(&boneRows) / 4u {
        return IDENTITY;
    }
    let row = index * 4u;
    return mat4x4<f32>(
        bitcast<vec4<f32>>(boneRows[row]),
        bitcast<vec4<f32>>(boneRows[row + 1u]),
        bitcast<vec4<f32>>(boneRows[row + 2u]),
        bitcast<vec4<f32>>(boneRows[row + 3u]),
    );
}

// `firstBone` and `skin` are materialID.y and .z of the instance. `skin` is 0 if it isn't animated, 1 if every vertex has one
// bone, and with the highest bit it is weighted: the other bits and the vertex give the row.
fn GetBoneMatrix(firstBone: u32, skin: u32, vertex: u32, vertexBone: i32) -> mat4x4<f32> {
    if (skin & 0x80000000u) != 0u {
        let row = (skin + vertex) & 0x7FFFFFFFu;
        if row >= arrayLength(&boneRows) {
            return IDENTITY;
        }
        let bones = boneRows[row];
        let weights = unpack4x8unorm(bones.z);
        return ReadBone(firstBone + (bones.x & 0xFFFFu)) * weights.x
            + ReadBone(firstBone + (bones.x >> 16u)) * weights.y
            + ReadBone(firstBone + (bones.y & 0xFFFFu)) * weights.z
            + ReadBone(firstBone + (bones.y >> 16u)) * weights.w;
    }
    if normalWBoneTransform {
        return ReadBone(firstBone + (bitcast<u32>(vertexBone) & 0xFFu));
    }
    return IDENTITY;
}

// The upper left of a matrix, for directions
fn Rotation(matrix: mat4x4<f32>) -> mat3x3<f32> {
    return mat3x3<f32>(matrix[0].xyz, matrix[1].xyz, matrix[2].xyz);
}
