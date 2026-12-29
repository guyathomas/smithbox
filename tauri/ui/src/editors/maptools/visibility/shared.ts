import { resource, type Event, type ProjectApi } from '$lib/api'
import { afterSelecting, t, type MenuItem } from '$lib/kit'
import { defineShortcuts, openTool, type Shortcut } from '$lib/shell'
import type { EyeAction, Mode, Presence } from '../../../bindings/ed-maptools/visibility'
import { item } from '../../map/ui/menus'
import { isOf, run } from '../../map/ui/shared.svelte'

export const label = (key: string, ...args: unknown[]) => t('MAP_Visibility_' + key, ...args)
export const session = (key: string, ...args: unknown[]) => t('MAP_SessionPreview_' + key, ...args)
export const title = (key: string) => t('MAP_ToolWindow_' + key)
export const modes = ['Show', 'Hide', 'Flip'] as const
export const presence = ['Dummy', 'Normal', 'Absent', 'Present'] as const

export function changed(event: Event, api: ProjectApi, view: number) {
  return isOf(event, api.id, view) || (event.kind === 'doc-changed' && event.project === api.id)
}

export function overview(api: ProjectApi, view: () => number) {
  return resource(() => api.call('map/visibility/page', view()), {
    outdated: (event) => changed(event, api, view()) || isOf(event, api.id),
  })
}

const key = { Show: 'Enable', Hide: 'Disable', Flip: 'Flip' } as const
const gameKeys = {
  Dummy: 'MapEditor_Make_Dummy_Object',
  Normal: 'MapEditor_Make_Normal_Object',
  Present: 'MapEditor_Enable_Game_Presence',
  Absent: 'MapEditor_Disable_Game_Presence',
} as const

export function install(api: ProjectApi, current: () => number) {
  const edit = (action: EyeAction) =>
    run(afterSelecting(() => api.call('map/visibility/editor', { view: current(), action })))
  const game = (action: Presence) =>
    run(afterSelecting(() => api.call('map/visibility/game', { view: current(), action })))
  const keys: Shortcut[] = []
  const bind = (id: Shortcut['id'], fn: () => void) => keys.push({ id, context: 'map', run: fn })
  const local = (mode: Mode) => `MapEditor_Visibility_${key[mode]}` as const
  const global = (mode: Mode) => `MapEditor_Global_Visibility_${key[mode]}` as const
  for (const mode of modes) {
    bind(local(mode), () => edit({ Selection: mode }))
    bind(global(mode), () => edit({ All: mode }))
  }
  for (const action of presence) bind(gameKeys[action], () => game(action))
  defineShortcuts(keys)
  return (disabled: boolean | string): MenuItem => ({
    label: title('Visibility'),
    items: [
      item('MAP_ToolWindow_Editor_Visibility', () => openTool('map/visibility')),
      '-',
      ...modes.map((mode) =>
        item('MAP_Visibility_' + mode + 'Selection', () => edit({ Selection: mode }), {
          disabled,
          shortcut: local(mode),
        }),
      ),
      ...modes.map((mode) =>
        item('MAP_Visibility_' + mode + 'All', () => edit({ All: mode }), { shortcut: global(mode) }),
      ),
      '-',
      item('MAP_Visibility_Focus', () => edit('Focus'), { disabled }),
      item('MAP_Visibility_ClearFocus', () => edit('ClearFocus')),
    ],
  })
}
