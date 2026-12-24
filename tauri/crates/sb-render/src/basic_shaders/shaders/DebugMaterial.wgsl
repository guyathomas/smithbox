// The material of markers and grids, laid out as DebugMaterial in debug_material.rs, which says what each field means.

struct debugMaterial {
    // RGBA as bytes
    color: u32,
    gridCells: f32,
    fadeDistance: f32,
    gridFlags: u32,
    offset: vec2<f32>,
    lineWidth: f32,
}

@group(4) @binding(0) var<storage, read> debugMaterials: array<debugMaterial>;
