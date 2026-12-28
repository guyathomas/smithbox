import type { Settings } from '../../../bindings/sb-settings/settings'

export const effectFilters = ['Display_Fx', 'Display_Effects', 'Display_Hit_Effects'] as const
export const overlays = [
  'Display_Bullets',
  'Display_Impacts',
  'Display_Trails',
  'Display_Reach',
  'Display_Damage',
  'Display_Target',
  'Display_Target_Path',
  'Display_Wall',
  'Display_Ground_Grid',
] as const
export const filters = [...effectFilters, ...overlays, 'Frame_On_Select', 'Show_Community_Names'] as const
export const playFlags = ['Auto_Play_On_Select', 'Frame_On_Select', 'Loop'] as const
export type Filter = (typeof filters)[number]
export type Flag = Filter | (typeof playFlags)[number]
export const pref = (name: Flag) => ('ProjectileEditor_' + name) as `ProjectileEditor_${Flag}`

export function disabled(key: Flag, values: Partial<Settings>) {
  return (key === 'Display_Effects' || key === 'Display_Hit_Effects') && values.ProjectileEditor_Display_Fx === false
}
export function reroll(seed: number | undefined) {
  return ((seed ?? 1) + 1) | 0
}
export function color(rgb: number[]) {
  return 'rgb(' + rgb.map((v) => Math.round(255 * v)).join(' ') + ')'
}
