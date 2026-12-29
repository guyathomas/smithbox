import { hasText, type MenuItem } from '$lib/kit'
import { settingsOf } from '$lib/shell'
import type { Settings } from '../../../bindings/sb-settings/settings'
import { l } from './session.svelte'

type Switch = { [K in keyof Settings]: Settings[K] extends boolean ? K : never }[keyof Settings]
type Filter = readonly [Switch, string]

export const fx = [
  ['LuaEditor_TimeAct_Effects', 'Filters_Fx'],
  ['LuaEditor_Display_Tae_Effects', 'Filters_Tae_Effects'],
  ['LuaEditor_Display_Bullet_Effects', 'Filters_Bullet_Effects'],
  ['LuaEditor_Display_Hit_Effects', 'Filters_Hit_Effects'],
] as const satisfies readonly Filter[]
export const overlays = [
  ['LuaEditor_Display_Bullets', 'Filters_Bullets'],
  ['LuaEditor_Display_Reach', 'Filters_Reach'],
  ['LuaEditor_Display_Trails', 'Filters_Trails'],
  ['LuaEditor_Display_Impacts', 'Filters_Impacts'],
] as const satisfies readonly Filter[]
export const blend = ['LuaEditor_Blend_Animations', 'Filters_Blend'] as const
export const target = ['LuaEditor_Display_Target', 'Filters_Target'] as const
export const crosshair = ['LuaEditor_FirstPerson_Crosshair', 'FirstPerson_Crosshair'] as const
export const events = ['LuaEditor_TimeAct_Log_All_Events', 'TAE_Log_All'] as const
export const bullets = ['LuaEditor_TimeAct_Bullets', 'TAE_Show_Bullets'] as const
const all = [...fx, ...overlays, blend, target, crosshair, events, bullets] as const
export type Toggle = (typeof all)[number]
export const tip = (text: string) => (hasText('LUA_' + text + '_TT') ? l(text + '_TT') : undefined)
export function filters() {
  const settings = settingsOf([...all.map(([key]) => key), 'LuaEditor_Blend_Default_Time'] as const)
  function item([key, text]: Toggle): MenuItem {
    return {
      label: l(text),
      tip: key === crosshair[0] ? l('Viewport_Crosshair_TT') : tip(text),
      checked: settings.values[key] ?? false,
      onselect: () => settings.set({ [key]: !settings.values[key] }),
    }
  }
  function menu(): MenuItem[] {
    return [
      item(target),
      item(crosshair),
      '-',
      { label: l('Filters_Effects_Header'), items: fx.map(item) },
      { label: l('Filters_Overlays_Header'), items: overlays.map(item) },
      { label: l('Filters_Animation_Header'), items: [item(blend)] },
    ]
  }
  return { settings, menu }
}
