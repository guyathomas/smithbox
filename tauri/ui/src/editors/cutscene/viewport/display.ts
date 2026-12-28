import { t, type MenuItem } from '$lib/kit'
import { settingsOf } from '$lib/shell'
import { cameraMenu, settingKeys } from '../ui/menus'

export const scene = [
  ['CutsceneEditor_Load_Map', 'CUTSCENE_FiltersTool_Map', 'Map'],
  ['CutsceneEditor_Map_Load_Assets', 'CUTSCENE_FiltersTool_Map_Assets', 'Cubes'],
  ['CutsceneEditor_Map_Load_Characters', 'CUTSCENE_FiltersTool_Map_Characters', 'Users'],
  ['CutsceneEditor_Load_Models', 'CUTSCENE_FiltersTool_Models', 'Male'],
] as const
export const overlays = [
  ['CutsceneEditor_Display_Camera_Path', 'CUTSCENE_FiltersTool_Camera_Path', 'Road'],
  ['CutsceneEditor_Display_Camera', 'CUTSCENE_FiltersTool_Camera', 'Camera'],
  ['CutsceneEditor_Display_Markers', 'CUTSCENE_FiltersTool_Markers', 'MapMarker', 'CUTSCENE_Menu_Display_Markers_TT'],
  [
    'CutsceneEditor_Display_Subtitles',
    'CUTSCENE_FiltersTool_Subtitles',
    'Commenting',
    'CUTSCENE_Menu_Display_Subtitles_TT',
  ],
  ['CutsceneEditor_Display_Fades', 'CUTSCENE_FiltersTool_Fades', 'Adjust'],
  ['CutsceneEditor_Display_Effects', 'CUTSCENE_FiltersTool_Effects', 'Fire'],
] as const
export const playback = [
  ['CutsceneEditor_Play_Voices', 'CUTSCENE_FiltersTool_Voices', 'Microphone', 'CUTSCENE_Menu_Play_Voices_TT'],
  ['CutsceneEditor_Play_Sounds', 'CUTSCENE_FiltersTool_Sounds', 'VolumeUp', 'CUTSCENE_Menu_Play_Sounds_TT'],
] as const
export const quick = [
  ...scene,
  ...overlays,
  ...playback,
  ['CutsceneEditor_Look_Through_Camera', 'CUTSCENE_Menu_Look_Through', 'Eye'],
] as const
export type Row = (typeof quick)[number]
type Key = Row[0]

export function display() {
  const settings = settingsOf([...new Set([...settingKeys, ...quick.map(([key]) => key)])])
  const checked = (key: Key) => settings.values[key] ?? false
  const disabled = (key: Key) => key.startsWith('CutsceneEditor_Map_') && !checked('CutsceneEditor_Load_Map')
  const toggle = (key: Key) => settings.set({ [key]: !checked(key) })
  const entries = (rows: readonly Row[]): MenuItem[] =>
    rows.map(([key, label, icon, tip]) => ({
      label: t(label),
      tip: t(tip ?? label + '_TT'),
      icon,
      checked: checked(key),
      disabled: disabled(key),
      onselect: () => toggle(key),
    }))
  const menu = (): MenuItem[] => [
    { label: t('CUTSCENE_FiltersTool_Scene_Header'), items: entries(scene) },
    { label: t('CUTSCENE_FiltersTool_Overlays_Header'), items: entries(overlays) },
    { label: t('CUTSCENE_FiltersTool_Playback_Header'), items: entries(playback) },
    { label: t('CUTSCENE_Menu_Camera'), items: cameraMenu(settings) },
  ]
  return { checked, disabled, toggle, menu, settings }
}
