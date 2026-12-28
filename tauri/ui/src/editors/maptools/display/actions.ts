import type { ProjectApi } from '$lib/api'
import { afterSelecting, t } from '$lib/kit'
import { defineShortcuts, type Shortcut } from '$lib/shell'
import type { Action, EditSet, Page } from '../../../bindings/ed-maptools/display'
import { run } from '../../map/ui/shared.svelte'

export const l = (key: string, ...args: unknown[]) => t('MAP_DisplayGroups_' + key, ...args)
export type Send = (action: Action) => Promise<void>
export const has = (words: number[], i: number) => !!((words[i >>> 5] ?? 0) & (1 << (i & 31)))

export function painted(words: number[], bits: number[], value: boolean) {
  const groups = [...words]
  for (const bit of bits) {
    const word = bit >>> 5
    const mask = 1 << (bit & 31)
    if (word < groups.length) groups[word] = (value ? groups[word]! | mask : groups[word]! & ~mask) >>> 0
  }
  return groups
}

export function numbers(words: number[]) {
  const items: number[] = []
  for (let i = 0; i < words.length * 32; i++) if (has(words, i)) items.push(i)
  return items.length ? items.slice(0, 12).join(', ') + (items.length > 12 ? ' …' : '') : '—'
}

export const er = (page: Page) => (page.loader ? '_ErLayout' : '')
export const labels = (page: Page) => {
  const keys: Record<EditSet, string[]> = {
    Main: ['Target_Draw' + er(page), 'Target_Display' + er(page)],
    Alternate: ['Alt_Draw', 'Alt_Display'],
    AlternateMask: ['Draw_Mask', 'Display_Mask'],
    Backread: ['Backread'],
    Navmesh: ['Navmesh'],
    StandingDraw: ['Standing_Draw'],
    ConnectTarget: ['Connect_Target'],
  }
  return keys[page.edit].map((name) => l('Column_' + name))
}

export function install(api: ProjectApi, current: () => number) {
  const shortcut = (id: Shortcut['id'], action: Action): Shortcut => ({
    id,
    context: 'map',
    run: () =>
      run(
        afterSelecting(async () => {
          const view = current()
          const stamp = action.kind === 'Copy' ? (await api.call('map/display/page', view)).stamp : null
          await api.call('map/display/action', { view, stamp, action })
        }),
      ),
  })
  defineShortcuts([
    shortcut('MapEditor_Show_All_Display_Groups', { kind: 'ShowAll', enabled: true }),
    shortcut('MapEditor_Hide_All_Display_Groups', { kind: 'ShowAll', enabled: false }),
    shortcut('MapEditor_View_Display_Group', { kind: 'ViewFrom', connect: false }),
    shortcut('MapEditor_View_Draw_Group', { kind: 'Selection', replace: true }),
    shortcut('MapEditor_Apply_Display_Group', { kind: 'Copy', column: 1 }),
    shortcut('MapEditor_Apply_Draw_Group', { kind: 'Copy', column: 0 }),
    shortcut('MapEditor_Select_Display_Group_Highlights', { kind: 'Preset', op: { kind: 'Last' }, previous: null }),
  ])
}
