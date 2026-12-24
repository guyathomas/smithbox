// What every shader of the scene reads of a frame, at group 0, binding 0, laid out as SceneParams in params.rs, which says
// what each field means. A test compares the two. The names are those of the C# program's SceneParams.glsl.
//
// The cursor isn't here: for a click the scene is drawn once more, into the target of picking.rs.

const MAX_SCENE_LIGHTS: u32 = 16u;

struct sceneLight {
    positionRange: vec4<f32>,
    directionType: vec4<f32>,
    colorIntensity: vec4<f32>,
    spot: vec4<f32>,
}

struct sceneParams {
    projection: mat4x4<f32>,
    view: mat4x4<f32>,
    eye: vec4<f32>,

    envmap: u32,
    ambientLightMult: f32,
    directLightMult: f32,
    indirectLightMult: f32,
    emissiveMapMult: f32,
    sceneBrightness: f32,
    simpleFlverBrightness: f32,
    simpleFlverSaturation: f32,
    selectionColor: vec4<f32>,
    outlineColor: vec4<f32>,
    EnableDithering: u32,
    EnableTinting: u32,
    ditherOpacity: f32,

    lightCount: u32,
    lights: array<sceneLight, MAX_SCENE_LIGHTS>,

    materialTime: f32,
    windPeriod: f32,
    materialFeatures: u32,
    sceneDepthTexture: u32,
    wind: vec4<f32>,

    collisionOpacity: f32,
    navVolumeSliceHeight: f32,
    navVolumeSliceFlags: u32,

    irradianceVolumeStart: u32,
    irradianceVolumeCount: u32,
    irradianceVolumeExposure: f32,
    irradianceVolumeFlags: u32,

    mapLightingFlags: u32,
    envMapScale: vec4<f32>,
    envMapSaturate: f32,

    mapLightStart: u32,
    mapLightCount: u32,
    lightmapStart: u32,
    lightingDebugView: u32,

    shadowMatrices: array<mat4x4<f32>, 4>,
    shadowSplits: vec4<f32>,
    shadowTexelSizes: vec4<f32>,
    shadowDepthScales: vec4<f32>,
    shadowTexture: u32,
    shadowCascadeCount: u32,
    shadowFadeStart: f32,
    shadowFadeEnd: f32,
    shadowDepthBias: f32,
    shadowSlopeBias: f32,
    shadowCascadeFade: f32,
    shadowStrength: f32,
    shadowMapSize: f32,

    wetAlbedo: vec4<f32>,
    wetShininess: vec4<f32>,

    fogVolumeTexture: u32,
    fogNear: f32,
    fogLogRatio: f32,
    fogSlices: f32,
    fogRange: vec4<f32>,
    fogDensity: vec4<f32>,
    fogExtinction: vec4<f32>,
    fogSky: vec4<f32>,
    fogDirect: vec4<f32>,
    fogOpposite: vec4<f32>,
    fogSun: vec4<f32>,

    rainMatrix: mat4x4<f32>,
    rainTexture: u32,
    rainMapSize: f32,
    rainTexelSize: f32,
    rainDepthScale: f32,

    cameraClip: vec4<f32>,

    wireframeColor: vec4<f32>,
    wireframeParams: vec4<f32>,

    lightClusterStart: u32,
    lightClustersBuilt: u32,
    lightClusterDepth: vec4<f32>,
}

@group(0) @binding(0) var<uniform> sceneparam: sceneParams;

// Whether a place is so near to the eye that it is left out. Then `discard`.
fn IsClippedByCamera(worldPos: vec3<f32>) -> bool {
    return sceneparam.cameraClip.x > 0.0 && distance(worldPos, sceneparam.eye.xyz) < sceneparam.cameraClip.x;
}

// An orthographic or oblique projection keeps w at 1
fn SceneIsOrthographic() -> bool {
    return abs(sceneparam.projection[2][3]) < 1e-6;
}

// The unit direction from a place back to the viewer. The lines of sight of a perspective camera meet at the eye. Those of
// an orthographic one are parallel, and its eye is only the middle of a slab that also shows what is behind it, so the
// direction is the same everywhere: back along the view, sheared for an oblique projection, whose clip x and y gain
// projection[2][0] and [2][1] for each unit of depth.
fn SceneViewDirection(worldPos: vec3<f32>) -> vec3<f32> {
    let projection = sceneparam.projection;
    if SceneIsOrthographic() {
        let sight = vec3<f32>(-projection[2][0] / projection[0][0], -projection[2][1] / projection[1][1], 1.0);
        let view = mat3x3<f32>(sceneparam.view[0].xyz, sceneparam.view[1].xyz, sceneparam.view[2].xyz);
        return -normalize(transpose(view) * sight);
    }
    return normalize(sceneparam.eye.xyz - worldPos);
}
