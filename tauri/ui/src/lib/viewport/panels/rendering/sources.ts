import { t } from '$lib/kit'
import type { SettingsChange } from '$lib/settings'
import type { Details } from '../../../../bindings/ed-map/scene'
import type { NumberKey } from '../keys'

export const drawFields = [
  ['LightBank', 'Viewport_Map_DrawParam_Light_Row'],
  ['ToneMapBank', 'Viewport_Map_DrawParam_ToneMap_Row'],
  ['ShadowBank', 'Viewport_Map_DrawParam_Shadow_Row'],
  ['ToneCorrectBank', 'Viewport_Map_DrawParam_ToneCorrect_Row'],
  ['FogBank', 'Viewport_Map_DrawParam_Fog_Row'],
] as const satisfies ReadonlyArray<readonly [string, NumberKey]>

export function selectRows(rows?: readonly number[]): SettingsChange {
  return Object.fromEntries(drawFields.map(([, key], index) => [key, rows?.[index] ?? -1]))
}

export function environment(name: string): SettingsChange {
  return { Viewport_Environment_Map: name, Viewport_Environment_Volume: -1 }
}

/** Put the chosen area's files first. Preserve a file that came from another area. */
export function byArea(details: Pick<Details, 'candidates' | 'files'>) {
  return Array.from(new Set([...details.candidates, ...details.files]))
}

export const times = [
  [0, 'Morning'],
  [4, 'Noon_A'],
  [8, 'Noon_B'],
  [12, 'Evening'],
  [15, 'Night'],
  [21, 'Deep_Night_A'],
  [22.5, 'Deep_Night_B'],
] as const

export const channelLabels: Record<string, string> = {
  SunDiffuse: 'Sun',
  SunAngle: 'Sun_Angle',
  SunSpecular: 'Sun_Specular',
  Light1: 'Light1',
  Local1: 'LocalLight1',
  Local2: 'LocalLight2',
  Sky: 'Hemi_Up',
  Ground: 'Hemi_Down',
  Exposure: 'Exposure',
  Gray: 'Auto_Exposure',
  EnvMap: 'EnvMap',
  Background: 'Background',
}

export const channelLabel = (key: string) =>
  t(channelLabels[key] ? 'VIEWPORT_Menubar_Map_Lighting_Row_' + channelLabels[key] : 'VIEWPORT_Shading_' + key)
