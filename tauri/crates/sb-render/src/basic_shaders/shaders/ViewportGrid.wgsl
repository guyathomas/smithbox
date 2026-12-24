// A grid on a square plane, whose vertices go from -1 to 1 in x and z. Its material says how many cells it has, how far they
// are seen and which lines stand out.

#include "SceneParams.wgsl"
#include "InstanceData.wgsl"
#include "SceneOutput.wgsl"
#include "DebugMaterial.wgsl"

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) plane: vec2<f32>,
    @location(1) fromCamera: vec3<f32>,
    @location(2) @interpolate(flat) material: u32,
}

// Moves the grid towards the camera by this share of its distance, a millimetre at ten metres, so that it doesn't flicker on a
// floor. A bias of the card would grow with the slope and bring the grid in front of what stands on it.
const DEPTH_BIAS: f32 = 1.0e-4;

@vertex fn vs_main(@location(0) position: vec3<f32>, @builtin(instance_index) index: u32) -> Varyings {
    let instance = idata[index];
    let seen = sceneparam.view * instance.world * vec4<f32>(position, 1.0);
    var onScreen = sceneparam.projection * seen;
    onScreen.z *= 1.0 + DEPTH_BIAS;
    return Varyings(onScreen, position.xz, seen.xyz, instance.materialID.x);
}

const AXIS_LINES: u32 = 1u;

// The share of the fade distance where the fade begins
const DISTANCE_FADE_START: f32 = 0.5;

// Lines fade out as their cells shrink from 8 pixels to 2. Below that they would only shimmer.
const FADE_START: f32 = 1.0 / 8.0;
const FADE_END: f32 = 1.0 / 2.0;

// In pixels
const MINOR_WIDTH: f32 = 1.0;
const MAJOR_WIDTH: f32 = 1.5;
const AXIS_WIDTH: f32 = 2.0;

// How opaque the other lines are where there are major ones
const MINOR_ALPHA: f32 = 0.45;

// The lines along x and along z
const AXIS_X_COLOR: vec3<f32> = vec3<f32>(0.85, 0.25, 0.25);
const AXIS_Z_COLOR: vec3<f32> = vec3<f32>(0.25, 0.45, 0.9);

// How much of a pixel a line covers that is so many pixels away
fn LineCoverage(pixelsAway: vec2<f32>, width: f32) -> vec2<f32> {
    return 1.0 - clamp(pixelsAway - (width - 1.0) * 0.5, vec2<f32>(0.0), vec2<f32>(1.0));
}

// The same for the lines at all whole numbers of `cell`
fn GridCoverage(cell: vec2<f32>, cellsPerPixel: vec2<f32>, width: f32) -> f32 {
    let pixelsAway = abs(fract(cell - 0.5) - 0.5) / cellsPerPixel;
    let fade = 1.0 - smoothstep(vec2<f32>(FADE_START), vec2<f32>(FADE_END), cellsPerPixel);
    let lines = LineCoverage(pixelsAway, width) * fade;
    return max(lines.x, lines.y);
}

@fragment fn fs_main(in: Varyings) -> @location(0) vec4<f32> {
    let grid = debugMaterials[in.material];
    let majorInterval = f32(grid.gridFlags >> 16u);
    let lineWidth = max(grid.lineWidth, 0.25);

    // The plane is a cell larger than the grid, so that its edge doesn't cut the outer lines in half. Cells are counted from
    // the middle of the plane, not of the grid, which keeps them exact far away.
    let cell = in.plane * (grid.gridCells + 1.0);
    let across = dpdx(cell);
    let down = dpdy(cell);
    let cellsPerPixel = vec2<f32>(length(vec2<f32>(across.x, down.x)), length(vec2<f32>(across.y, down.y)));

    var lines = GridCoverage(cell, cellsPerPixel, MINOR_WIDTH * lineWidth);
    if majorInterval > 1.0 {
        let offset = grid.offset - majorInterval * floor(grid.offset / majorInterval);
        let major = (cell + offset) / majorInterval;
        lines = max(lines * MINOR_ALPHA, GridCoverage(major, cellsPerPixel / majorInterval, MAJOR_WIDTH * lineWidth));
    }

    let base = unpack4x8unorm(grid.color);
    var color = base.rgb;
    var alpha = base.a * lines;
    if (grid.gridFlags & AXIS_LINES) != 0u {
        // x is the line where x is 0, which runs along z. There is only one of each, so they don't fade with the cells.
        let axes = LineCoverage(abs(cell + grid.offset) / cellsPerPixel, AXIS_WIDTH * lineWidth);
        color = mix(mix(color, AXIS_Z_COLOR, axes.x), AXIS_X_COLOR, axes.y);
        alpha = max(alpha, base.a * max(axes.x, axes.y));
    }

    let pixelsOutside = (abs(cell) - grid.gridCells) / cellsPerPixel;
    var coverage = alpha * (1.0 - clamp(max(pixelsOutside.x, pixelsOutside.y), 0.0, 1.0));
    if grid.fadeDistance > 0.0 {
        coverage *= 1.0 - smoothstep(grid.fadeDistance * DISTANCE_FADE_START, grid.fadeDistance, length(in.fromCamera));
    }
    if coverage <= 0.0 {
        discard;
    }
    return DisplayColor(vec4<f32>(color, coverage));
}
