import { t, type IconName, type MenuItem } from '$lib/kit'
import { settingsOf } from '$lib/shell'
import type { Settings } from '../../../bindings/sb-settings/settings'

type Switch = { [K in keyof Settings]: Settings[K] extends boolean ? K : never }[keyof Settings]
type Toggle = readonly [Switch, string, IconName?]

const bones = [
  ['TimeActEditor_DisplayDummies', 'MODEL_Framework_Filter_DummyPoly', 'MapMarker'],
  ['TimeActEditor_DisplayDummyLabels', 'MODEL_Framework_Filter_DummyPoly_Labels'],
  ['TimeActEditor_DisplayNodes', 'MODEL_Framework_Filter_Bone', 'Sitemap'],
  ['TimeActEditor_DisplayNodeLabels', 'MODEL_Framework_Filter_Bone_Labels'],
] as const satisfies readonly Toggle[]

export const display = [
  ['TimeActEditor_Display_Effects', 'TAE_Editor_Options_Display_Effects', 'Magic'],
  ['TimeActEditor_Display_Event_Markers', 'TAE_Editor_Options_Event_Markers', 'DotCircleO'],
  ['TimeActEditor_Display_Attack_Capsules', 'TAE_Editor_Options_Attack_Capsules', 'Crosshairs'],
  ['TimeActEditor_Display_Root_Motion', 'TAE_Editor_Options_Root_Motion_Path', 'Road'],
] as const satisfies readonly Toggle[]

export const playback = [
  ['TimeActEditor_Play_Event_Sounds', 'TAE_Editor_Options_Play_Event_Sounds', 'VolumeUp'],
  ['TimeActEditor_Apply_Root_Motion', 'TAE_Editor_Options_Apply_Root_Motion', 'Arrows'],
  ['TimeActEditor_Auto_Play_Animation', 'TAE_Editor_Options_Auto_Play'],
] as const satisfies readonly Toggle[]

const all = [...bones, ...display, ...playback]
export type Key = (typeof all)[number][0]
export function filters() {
  const settings = settingsOf(all.map(([key]) => key))
  const toggle = (key: Key) => settings.set({ [key]: !settings.values[key] })
  function menu(): MenuItem[] {
    return all.map(([key, text]) => ({
      label: t(text),
      tip: t(text + '_TT'),
      checked: settings.values[key] ?? false,
      onselect: () => toggle(key),
    }))
  }
  const quick = all.flatMap(([key, text, icon]) => (icon ? [{ key, text, icon }] : []))
  return { settings, toggle, menu, quick }
}
