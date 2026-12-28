import type { Range } from '$lib/kit'
import type { CheckKey, ColorKey, NumberKey } from '../keys'

export type Field = { text: string; requires?: CheckKey } & (
  | { kind: 'check'; name: CheckKey }
  | { kind: 'color'; name: ColorKey }
  | { kind: 'value'; name: NumberKey; range: Range; late: boolean }
  | { kind: 'menu'; name: NumberKey; choices: readonly (number | string)[] }
)

export const render = (key: string) => 'VIEWPORT_Rendering_' + key
export const menu = (key: string) => 'VIEWPORT_Menubar_' + key

function check(name: CheckKey, text: string, requires?: CheckKey): Field {
  return { kind: 'check', name, text, requires }
}
function color(name: ColorKey, text: string): Field {
  return { kind: 'color', name, text }
}
function value(
  name: NumberKey,
  text: string,
  min: number,
  max: number,
  step = 0.01,
  requires?: CheckKey,
  late = false,
): Field {
  return { kind: 'value', name, text, requires, range: { min, max, step, perUnit: step === 1 ? 1 : undefined }, late }
}
function select(name: NumberKey, text: string, choices: readonly (number | string)[], requires?: CheckKey): Field {
  return { kind: 'menu', name, text, choices, requires }
}

export const mode = [
  select('Viewport_Render_Mode', menu('Header_Rendering_RenderMode'), [
    menu('Setting_Render_Mode_Editor'),
    menu('Setting_Render_Mode_Game'),
  ]),
]

export const sun = [
  color('Viewport_Scene_Sun_Color', render('Sun_Color')),
  value('Viewport_Scene_Sun_Intensity', render('Sun_Intensity'), 0, 5),
]
export const multipliers = [
  value('Viewport_Scene_Direct_Light_Mult', menu('Scene_Direct_Light_Mult'), 0, 3),
  value('Viewport_Scene_Indirect_Light_Mult', menu('Scene_Indirect_Light_Mult'), 0, 3),
  value('Viewport_Scene_Brightness', menu('Scene_Light_Brightness'), 0, 5),
]
export const camera = [
  check('Viewport_Camera_Light', render('Camera_Light')),
  color('Viewport_Camera_Light_Color', render('Camera_Light_Color')),
  value('Viewport_Camera_Light_Intensity', render('Camera_Light_Intensity'), 0, 50, 0.1, 'Viewport_Camera_Light'),
  value('Viewport_Camera_Light_Range', render('Camera_Light_Range'), 1, 100, 0.5, 'Viewport_Camera_Light'),
]

export const drawParam = [
  check('Viewport_Post_Tone_Correction', render('DrawParam_Tone_Correction')),
  check('Viewport_Post_Distance_Fog', render('DrawParam_Distance_Fog')),
  check('Viewport_Map_DrawParam_Env_Lighting', render('DrawParam_Env_Lighting')),
  check('Viewport_Map_DrawParam_Point_Lights', render('DrawParam_Point_Lights')),
  check('Viewport_Map_DrawParam_Per_Part', render('DrawParam_Per_Part')),
]
export const lighting = [
  value('Viewport_Map_Lighting_Exposure_Scale', menu('Map_Lighting_Exposure_Scale'), 0, 4),
  check('Viewport_Map_Lighting_Background', menu('Map_Lighting_Background')),
  check('Viewport_Map_Lighting_Model_Lights', menu('Map_Lighting_Model_Lights')),
]
export const hemi = [check('Viewport_Map_Lighting_Hemi_Inside_Volumes', menu('Map_Lighting_Hemi_Inside_Volumes'))]
export const lightmaps = [
  check('Viewport_Map_Lightmaps', menu('Map_Lighting_Lightmaps')),
  value(
    'Viewport_Map_Lightmap_Intensity',
    menu('Map_Lighting_Lightmap_Intensity'),
    0,
    32,
    0.1,
    'Viewport_Map_Lightmaps',
  ),
]
export const lightingDebug = [
  select(
    'Viewport_Lighting_Debug_View',
    menu('Map_Lighting_Debug_View'),
    ['Off', 'Source', 'Ambient', 'Sun_Mask'].map((key) => menu('Map_Lighting_Debug_' + key)),
  ),
]
export const follow = [
  check('Viewport_Map_Lighting_Follow_Bakes', menu('Map_Lighting_Follow_Bakes')),
  check(
    'Viewport_Map_Lighting_Load_All_Bakes',
    menu('Map_Lighting_Load_All_Bakes'),
    'Viewport_Map_Lighting_Follow_Bakes',
  ),
]
export const bakes = [
  value('Viewport_GI_Bake', menu('GI_Bake'), 0, 99, 1, undefined, true),
  check('Viewport_GI_Bake_Blend', menu('GI_Bake_Blend')),
  value('Viewport_GI_Blend_Bake', menu('GI_Blend_Bake'), 0, 99, 1, 'Viewport_GI_Bake_Blend', true),
  value('Viewport_GI_Blend_Ratio', menu('GI_Blend_Ratio'), 0, 1, 0.01, 'Viewport_GI_Bake_Blend'),
]
export const btl = [
  check('Viewport_BTL_Lights_Near_Camera', render('BTL_Near_Camera')),
  value('Viewport_BTL_Light_Radius', render('BTL_Radius'), 1, 1000, 1, 'Viewport_BTL_Lights_Near_Camera'),
  check('Viewport_BTL_Light_Use_Enable_Distance', render('BTL_Enable_Distance'), 'Viewport_BTL_Lights_Near_Camera'),
  value('Viewport_BTL_Light_Max_Count', render('BTL_Max_Count'), 0, 1024, 1),
  check('Viewport_Light_Clusters', render('Light_Clusters')),
]
export const shadows = [
  check('Viewport_Shadows', render('Shadows')),
  select('Viewport_Shadow_Resolution', render('Shadow_Resolution'), [1024, 2048, 4096], 'Viewport_Shadows'),
  value('Viewport_Shadow_Strength', render('Shadow_Strength'), 0, 1, 0.01, 'Viewport_Shadows'),
  value('Viewport_Shadow_Bias_Scale', render('Shadow_Bias_Scale'), 0, 8, 0.01, 'Viewport_Shadows'),
  check('Viewport_Shadows_Use_Msb_Flags', render('Shadows_Msb_Flags'), 'Viewport_Shadows'),
]
export const tone = [
  select(
    'Viewport_ToneMap',
    render('Tone_Map'),
    ['Gparam', 'Clamp', 'Reinhard', 'Filmic'].map((key) => render('Tone_Map_' + key)),
  ),
  value('Viewport_ToneMap_Exposure', render('Tone_Map_Exposure'), 0, 4),
  value('Viewport_ToneMap_White_Point', render('Tone_Map_White_Point'), 0.5, 8),
]
export const image = [
  check('Viewport_Post_Auto_Exposure', render('Post_Auto_Exposure_Enable')),
  check('Viewport_Post_Bloom', render('Post_Bloom_Enable')),
  value('Viewport_Post_Bloom_Strength', render('Post_Bloom_Strength'), 0, 2, 0.01, 'Viewport_Post_Bloom'),
  check('Viewport_Post_Glow', render('Post_Glow_Enable')),
  value('Viewport_Post_Glow_Strength', render('Post_Glow_Strength'), 0, 2, 0.01, 'Viewport_Post_Glow'),
  check('Viewport_Post_Color_Grading', render('Post_Color_Grading_Enable')),
]
export const aa = [
  check('Viewport_Post_Taa', render('Post_Taa_Enable')),
  check('Viewport_Post_Fxaa', render('Post_Fxaa_Enable')),
]
export const atmosphere = [
  check('Viewport_Post_Volumetric_Fog', render('Post_Volumetric_Fog_Enable')),
  value(
    'Viewport_Post_Fog_Density_Scale',
    render('Post_Fog_Density_Scale'),
    0,
    2,
    0.01,
    'Viewport_Post_Volumetric_Fog',
  ),
  check('Viewport_Post_Fog_Shadows', render('Post_Fog_Shadows_Enable'), 'Viewport_Post_Volumetric_Fog'),
  check('Viewport_Post_Fog_Local_Lights', render('Post_Fog_Local_Lights_Enable'), 'Viewport_Post_Volumetric_Fog'),
  check('Viewport_Post_Fog_Transparents', render('Post_Fog_Transparents_Enable'), 'Viewport_Post_Volumetric_Fog'),
  check('Viewport_Post_Light_Shafts', render('Post_Light_Shafts_Enable')),
]
export const surfaces = [
  check('Viewport_Post_Wet', render('Post_Wet_Enable')),
  check('Viewport_Post_Wet_Rain_Mask', render('Post_Wet_Rain_Mask_Enable'), 'Viewport_Post_Wet'),
  check('Viewport_Post_Ssao', render('Post_Ssao_Enable')),
  value('Viewport_Post_Ssao_Strength', render('Post_Ssao_Strength'), 0, 2, 0.01, 'Viewport_Post_Ssao'),
  check('Viewport_Post_Ssr', render('Post_Ssr_Enable')),
  value('Viewport_Post_Ssr_Strength', render('Post_Ssr_Strength'), 0, 1, 0.01, 'Viewport_Post_Ssr'),
]
export const surfaceView = [
  select(
    'Viewport_Post_Surface_View',
    render('Post_Surface_View'),
    [
      'None',
      'Normals',
      'Roughness',
      'Specular',
      'Indirect',
      'Occlusion',
      'Reflection',
      'Screen_Reflections',
      'Glow',
    ].map((key) => render('Post_Surface_View_' + key)),
  ),
]

export const animation = [
  check('Viewport_Enable_Material_Animation', menu('Setting_Material_Animation')),
  check('Viewport_Material_Wind', menu('Setting_Material_Wind'), 'Viewport_Enable_Material_Animation'),
  check(
    'Viewport_Material_Vertex_Animation',
    menu('Setting_Material_Vertex_Animation'),
    'Viewport_Enable_Material_Animation',
  ),
  check('Viewport_Material_Sway', menu('Setting_Material_Sway'), 'Viewport_Enable_Material_Animation'),
  check('Viewport_Material_Birds', menu('Setting_Material_Birds'), 'Viewport_Enable_Material_Animation'),
]
export const material = [
  check('Viewport_Material_Layer_Blending', menu('Setting_Material_Layer_Blending')),
  check('Viewport_Material_Overlays', menu('Setting_Material_Overlays')),
  check('Viewport_Material_Magma', menu('Setting_Material_Magma')),
  check('Viewport_Material_Emissive', menu('Setting_Material_Emissive')),
  check('Viewport_Material_UV_Scroll', menu('Setting_Material_UV_Scroll')),
]
export const shader = [
  check('Viewport_Material_Unlit', menu('Setting_Material_Unlit')),
  check('Viewport_Material_Water', menu('Setting_Material_Water')),
  check('Viewport_Material_Fur', menu('Setting_Material_Fur')),
]
export const wind = [
  value('Viewport_Wind_Strength', menu('Setting_Wind_Strength'), 0, 5),
  value('Viewport_Wind_Direction', menu('Setting_Wind_Direction'), 0, 360, 1),
]
export const display = [
  value('MapEditor_Grass_Density', render('Grass_Density'), 0.1, 4, 0.01, undefined, true),
  value('Viewport_Collision_Opacity', 'PREF_Viewport_Collision_Opacity', 0, 1, 0.01, undefined, true),
]
