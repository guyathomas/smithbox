import type { Settings, Vector3 } from '../../../../bindings/sb-settings/settings'
import { t } from '$lib/kit'
import { CUSTOM } from '../memory'
import FilterPreset from '../FilterPreset.svelte'
import MemoryProfile from '../MemoryProfile.svelte'
import { alpha, under, check, color, number, own, vector, type Item, type KeyOf, type Section } from './define'

const unlessCustom = (settings: Settings) => settings.Viewport_Load_Memory_Profile !== CUSTOM

const filterPreset = (at: number): Item => ({
  ...own('PREF_FilterPreset_Header', FilterPreset, { at, tip: undefined }),
  name: () => t('PREF_FilterPreset_Header', at),
})

const navmeshFaces = Array.from({ length: 12 }, (_, at) => ({
  ...color(`Viewport_Navmesh_Face_Color_${at + 1}` as KeyOf<Vector3>, { most: 255 }),
  title: 'PREF_Viewport_Navmesh_Face_Color',
  name: () => `${t('PREF_Viewport_Navmesh_Face_Color')} ${at + 1}`,
}))

export const viewport: Section[] = [
  {
    title: 'PREF_Category_General',
    items: [number('Viewport_Frame_Rate', { min: 20, max: 240, perUnit: 1 })],
  },
  {
    title: 'PREF_Category_Viewport_Rendering',
    items: [
      number('Viewport_Limit_Buffer_Indirect_Draw', { min: 0, perUnit: 1 }),
      number('Viewport_Limit_Buffer_Flver_Bone', { min: 0, perUnit: 1 }),
      check('Viewport_GPU_Wait_After_Submit'),
    ],
  },
  {
    title: 'PREF_Category_Viewport_Resource_Loading',
    items: [
      own('PREF_Viewport_Load_Memory_Profile', MemoryProfile),
      number('Viewport_Load_Memory_Budget_MB', { min: 0, step: 256, perUnit: 1 }, { disabled: unlessCustom }),
      number('Viewport_Load_Container_Readers', { min: 0, max: 256, perUnit: 1 }, { disabled: unlessCustom }),
    ],
  },
  {
    title: 'PREF_Category_Viewport_Model_Rendering',
    items: [
      check('Viewport_Enable_LOD_Facesets'),
      number('Viewport_Flat_Model_Brightness', { step: 0.01 }),
      number('Viewport_Flat_Model_Saturation', { step: 0.01 }),
    ],
  },
  {
    title: 'PREF_Category_Viewport_Selection',
    items: [
      check('Viewport_Enable_Selection_Outline'),
      check('Viewport_Enable_Selection_Tint'),
      check('Viewport_Enable_Selection_Dithering'),
      number('Viewport_Selection_Dither_Opacity', { step: 0.01 }),
      number('Viewport_Frame_Distance', { step: 0.1 }),
      vector('Viewport_Frame_Offset'),
    ],
  },
  {
    title: 'PREF_Category_Viewport_Coloring',
    items: [
      number('Viewport_Wireframe_Color_Variance', { min: 0, max: 1, step: 0.01 }),
      ...under('PREF_Viewport_Header_General', [
        color('Viewport_Bg_Color'),
        color('Viewport_Selection_Outline_Color'),
        color('Viewport_Selection_Tint_Color'),
        color('Viewport_Untextured_Selection_Tint_Color'),
        number('Viewport_Selection_Tint_Strength', { min: 0, max: 1, step: 0.01 }, { tip: undefined }),
      ]),
      ...under('PREF_Viewport_Header_Gizmo', [
        color('Viewport_Gizmo_X_Base_Color'),
        color('Viewport_Gizmo_X_Highlight_Color'),
        color('Viewport_Gizmo_Y_Base_Color'),
        color('Viewport_Gizmo_Y_Highlight_Color'),
        color('Viewport_Gizmo_Z_Base_Color'),
        color('Viewport_Gizmo_Z_Highlight_Color'),
      ]),
      ...under('PREF_Viewport_Header_Parts', [
        color('Viewport_Collision_Color', { most: 255 }),
        color('Viewport_High_Collision_Color', { most: 255 }),
        color('Viewport_FallProtection_Collision_Color', { most: 255 }),
        color('Viewport_Connect_Collision_Color', { most: 255 }),
        color('Viewport_Navmesh_Color', { most: 255 }),
        color('Viewport_Navmesh_Gate_Color', { most: 255 }),
      ]),
      ...under('PREF_Viewport_Header_Navmesh_Faces', navmeshFaces),
      // The colour of each hit filter comes with the map editor: which ones a game has is in its map metadata
      ...under('PREF_Viewport_Header_Collision_Hit_Filters', [
        check('Viewport_Collision_Color_By_Hit_Filter'),
        number('Viewport_Collision_Opacity', { min: 0, max: 1, step: 0.01 }),
      ]),
      ...under('PREF_Viewport_Header_Wireframes', [
        color('Viewport_Box_Region_Base_Color'),
        color('Viewport_Box_Region_Highlight_Color'),
        color('Viewport_Cylinder_Region_Base_Color'),
        color('Viewport_Cylinder_Region_Highlight_Color'),
        color('Viewport_Sphere_Region_Base_Color'),
        color('Viewport_Sphere_Region_Highlight_Color'),
        color('Viewport_Point_Region_Base_Color'),
        color('Viewport_Point_Region_Highlight_Color'),
        color('GFX_Renderable_LightProbeSphere_BaseColor', { title: 'PREF_Viewport_Light_Probe_Base_Color' }),
        color('GFX_Renderable_LightProbeSphere_HighlightColor', { title: 'PREF_Viewport_Light_Probe_Highlight_Color' }),
        alpha('Viewport_Region_Selection_Fill_Alpha'),
        color('Viewport_Dummy_Polygon_Base_Color'),
        color('Viewport_Dummy_Polygon_Highlight_Color'),
        alpha('Viewport_Dummy_Polygon_Alpha'),
        color('Viewport_Bone_Marker_Base_Color'),
        color('Viewport_Bone_Marker_Highlight_Color'),
        alpha('Viewport_Bone_Marker_Alpha'),
        color('Viewport_Character_Marker_Base_Color'),
        color('Viewport_Character_Marker_Highlight_Color'),
        alpha('Viewport_Character_Marker_Alpha'),
        color('Viewport_Object_Marker_Base_Color'),
        color('Viewport_Object_Marker_Highlight_Color'),
        alpha('Viewport_Object_Marker_Alpha'),
        color('Viewport_Player_Marker_Base_Color'),
        color('Viewport_Player_Marker_Highlight_Color'),
        alpha('Viewport_Player_Marker_Alpha'),
        color('Viewport_Other_Marker_Base_Color'),
        color('Viewport_Other_Marker_Highlight_Color'),
        alpha('Viewport_Other_Marker_Alpha'),
        color('Viewport_Point_Light_Highlight_Color'),
        color('Viewport_Spot_Light_Highlight_Color'),
        color('Viewport_Directional_Light_Highlight_Color'),
        color('Viewport_Auto_Invade_Marker_Base_Color'),
        color('Viewport_Auto_Invade_Marker_Highlight_Color'),
        color('Viewport_MultiPlayer_Wall_Base_Color'),
        color('Viewport_MultiPlayer_Wall_Highlight_Color'),
        color('Viewport_Map_Limit_Wall_Base_Color'),
        color('Viewport_Fog_Volume_Base_Color'),
        color('Viewport_Fog_Volume_Highlight_Color'),
        color('Viewport_Map_Limit_Wall_Highlight_Color'),
        color('Viewport_Level_Connector_Marker_Base_Color'),
        color('Viewport_Level_Connector_Marker_Highlight_Color'),
      ]),
    ],
  },
  {
    title: 'PREF_Category_Viewport_Filter_Presets',
    items: [...[1, 2, 3, 4, 5, 6].map(filterPreset)],
  },
]
