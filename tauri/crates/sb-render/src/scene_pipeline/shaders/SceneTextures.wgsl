// The textures that are drawn anew in each frame, bound by ViewGroup beside sceneparam. In the C# program they are in the table
// of all textures, but wgpu would have to make that again whenever one of them changes, and it can't hold depth.
//
// Where the field of sceneparam is 0, the texture is an empty one of a single texel.

// Of what is opaque, for what is drawn after it: sceneparam.sceneDepthTexture. 0 is the farthest.
@group(0) @binding(2) var sceneDepth: texture_depth_2d;
// Of all that was drawn before, for screen effects only
@group(0) @binding(3) var sceneColor: texture_2d<f32>;
// The parts of the sun's shadow: sceneparam.shadowTexture
@group(0) @binding(4) var shadowMap: texture_depth_2d;
// What the rain reaches: sceneparam.rainTexture
@group(0) @binding(5) var rainMap: texture_depth_2d;
// The light that fog adds, and in a what it lets through: sceneparam.fogVolumeTexture
@group(0) @binding(6) var fogVolume: texture_3d<f32>;
