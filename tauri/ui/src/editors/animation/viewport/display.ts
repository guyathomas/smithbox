import { settingsOf } from '$lib/shell'
import { opacity } from './opacity'

export const groups = [
  'ANIM_Config_Mesh_Header',
  'ANIM_Config_Skeleton_Header',
  'ANIM_Config_Root_Header',
  'ANIM_Compare_Menu',
] as const
export type Group = (typeof groups)[number]
export const toggles = [
  ['Interface_AnimationEditor_Skeleton', 'ANIM_Menu_Show_Skeleton', 'ANIM_Viewport_Show_Skeleton_TT', 'Male', true, 1],
  [
    'Interface_AnimationEditor_Skeleton_Joints',
    'ANIM_Viewport_Show_Joints',
    'ANIM_Viewport_Show_Joints_TT',
    'DotCircleO',
    true,
    1,
  ],
  ['Interface_AnimationEditor_Bone_Trail', 'ANIM_Bone_Trail', 'ANIM_Bone_Trail_TT', 'Random', true, 1],
  ['Interface_AnimationEditor_Onion_Skin', 'ANIM_Onion_Skin', 'ANIM_Onion_Skin_TT', 'Clone', false, 1],
  [
    'Interface_AnimationEditor_Root_Path',
    'ANIM_Viewport_Show_Root_Path',
    'ANIM_Viewport_Show_Root_Path_TT',
    'Road',
    true,
    2,
  ],
  [
    'Interface_AnimationEditor_Apply_Root_Motion',
    'ANIM_Viewport_Apply_Root_Motion',
    'ANIM_Viewport_Apply_Root_Motion_TT',
    'LocationArrow',
    false,
    2,
  ],
] as const
export type Toggle = (typeof toggles)[number][0]
const sliders = [
  ['Interface_AnimationEditor_Mesh_Opacity', 'ANIM_Viewport_Mesh_Opacity', 1, 0, 1, 0.01, 0],
  ['Interface_AnimationEditor_Joint_Size', 'ANIM_Viewport_Joint_Size', 1, 0.25, 4, 0.01, 1],
  ['Interface_AnimationEditor_Onion_Count', 'ANIM_Onion_Count', 2, 1, 4, 1, 1],
  ['Interface_AnimationEditor_Onion_Step', 'ANIM_Onion_Step', 5, 1, 30, 1, 1],
] as const

export const compare = ['ANIM_Compare_None', 'ANIM_Compare_Anibnd', 'ANIM_Compare_Vanilla'] as const

export function display() {
  const settings = settingsOf([
    ...toggles.map(([key]) => key),
    ...sliders.map(([key]) => key),
    'Interface_AnimationEditor_Compare',
  ])
  const skeleton = () => settings.values.Interface_AnimationEditor_Skeleton ?? true
  const checked = (key: Toggle) => settings.values[key] ?? toggles.find(([k]) => k === key)?.[4] ?? false
  return {
    settings,
    checked,
    toggle: (key: Toggle) => settings.set({ [key]: !checked(key) }),
    get mesh() {
      return (settings.values.Interface_AnimationEditor_Mesh_Opacity ?? 1) > 0
    },
    toggleMesh: () => void opacity.change(),
    adjust(key: (typeof sliders)[number][0], next: number) {
      if (key === 'Interface_AnimationEditor_Mesh_Opacity') return opacity.change(next)
      settings.set({ [key]: next })
    },
    disabled: (key: Toggle) =>
      !skeleton() &&
      (key === 'Interface_AnimationEditor_Skeleton_Joints' ||
        key === 'Interface_AnimationEditor_Bone_Trail' ||
        key === 'Interface_AnimationEditor_Onion_Skin'),
    sliders(group: Group) {
      return sliders
        .filter(([, , , , , , index]) => groups[index] === group)
        .map(([key, label, fallback, min, max, step, index]) => ({
          key,
          label,
          range: { min, max, step, perUnit: 1 / step },
          disabled:
            index === 1 &&
            (!skeleton() ||
              (key !== 'Interface_AnimationEditor_Joint_Size' && !checked('Interface_AnimationEditor_Onion_Skin'))),
          value: settings.values[key] ?? fallback,
        }))
    },
  }
}
export type DisplaySettings = ReturnType<typeof display>
