// The lightings of a view at group 0, binding 1, laid out as LightingSet in lighting_set.rs. A test compares the two. The first is
// the view's own: that of the map, or the viewport's sun. The others are for parts of a map with a lighting of their own,
// which an instance names in lighting.x.
//
// Read single fields, as lightingSets[set].sun.color, and never copy a whole entry: in the C# program that crashed the shader
// compiler of NVIDIA's driver.

struct directionalLight {
    direction: vec4<f32>,  // xyz: the direction the light travels in
    color: vec4<f32>,      // rgb: colour, a: intensity with the exposure
    specColor: vec4<f32>,  // the same for its highlights
}

struct sceneLighting {
    sun: directionalLight,

    // The light from above and below, already multiplied by intensity and exposure
    hemiUp: vec4<f32>,
    hemiDown: vec4<f32>,

    // For characters, if sceneparam.mapLightingFlags has 4: their sun, Light1, LocalLight1 and LocalLight2, and hemisphere
    modelLights: array<directionalLight, 4>,
    modelHemiUp: vec4<f32>,
    modelHemiDown: vec4<f32>,

    // The cubes that Demon's Souls lights its maps with, and 0 in other games
    envDiffuseScale: vec4<f32>,  // rgb: scales the diffuse cube, w: 1 if there are such cubes
    envSpecularScale: vec4<f32>,
    envDiffuseTexture: u32,      // in the table of cubes, 0xFFFFFFFF if it isn't loaded
    envSpecularTexture0: u32,
    envSpecularTexture1: u32,
    envSpecularTexture2: u32,
    envSpecularTexture3: u32,
}

const NO_ENV_TEXTURE: u32 = 0xFFFFFFFFu;

@group(0) @binding(1) var<storage, read> lightingSets: array<sceneLighting>;
