import { SvelteMap } from 'svelte/reactivity'
import { useProject, type Event } from '$lib/api'
import { t, type MenuAction, type MenuItem } from '$lib/kit'
import { openTool, report, settingsOf } from '$lib/shell'
import { useViewport } from '$lib/viewport/panels/active.svelte'
import type { LightingPicture, MapAction } from '../../../bindings/ed-gparam/viewport'

interface Scene {
  id: number | undefined
  picture: LightingPicture | undefined
}

interface Session {
  scene: Scene
  loading?: { map: string }
}

// Tool panels follow the active lease. No late completion from a replaced
// canvas may change the selection or loading status for the new one.
const sessions = new SvelteMap<number, Session>()

export function mount(scene: Scene) {
  $effect(() => {
    const id = scene.id
    if (id === undefined) return
    const session = $state<Session>({ scene })
    sessions.set(id, session)
    return () => {
      if (sessions.get(id) === session) sessions.delete(id)
    }
  })
}

export function invalidation(project: number, view: () => number) {
  return (event: Event) => {
    if (event.kind === 'settings-changed') {
      if (
        !event.keys.length ||
        event.keys.some(
          (key) =>
            key.startsWith('GFX_') || key === 'Viewport_Enable_Texturing' || key === 'Viewport_Shadows_Use_Msb_Flags',
        )
      )
        return 'reload' as const
      return event.keys.some((key) => key.startsWith('Viewport_') || key.startsWith('GparamEditor_Viewport_'))
    }
    if (event.kind === 'files-changed' && event.project === project) return 'reload' as const
    // A GPARAM that did not previously override a file can now supply a
    // weather overlay or a shared field.
    if (event.kind === 'doc-changed') return event.project === project
    return (
      event.kind === 'view-changed' &&
      event.project === project &&
      event.view === view() &&
      event.editor === 'gparam' &&
      event.change !== 'Closed'
    )
  }
}

export const switches = [
  ['GparamEditor_Viewport_Auto_Load_Map', 'Auto_Load', false],
  ['GparamEditor_Viewport_Load_Assets', 'Load_Assets', true],
  ['GparamEditor_Viewport_Follow_Value_Time', 'Follow_Value_Time', false],
] as const

export function usePreview() {
  const api = useProject()
  const view = useViewport()
  const session = $derived(view.id !== undefined ? sessions.get(view.id) : undefined)
  const settings = settingsOf(switches.map(([key]) => key))
  const shown = $derived(session?.scene.picture)
  function send(action: MapAction) {
    const viewport = view.id
    if (viewport === undefined || !session) return
    const current = session
    if (action.kind === 'Load') current.loading = { map: action.map }
    else if (action.kind === 'Unload') current.loading = undefined
    const requested = current.loading
    void api.call('gparam/viewport/choose', { viewport, action }).catch((error) => {
      if (action.kind === 'Load' && current.loading === requested) current.loading = undefined
      report(error)
    })
  }
  function load(map: string | null | undefined) {
    if (map) send({ kind: 'Load', map })
  }
  function actions(picked?: string): MenuAction[] {
    const names = ['Load_File_Map', 'Load_Chosen_Map', 'Frame_Map', 'Unload_Map'] as const
    const run = [
      () => load(shown?.fileMap),
      () => load(picked),
      () => send({ kind: 'Frame' }),
      () => send({ kind: 'Unload' }),
    ]
    const enabled = [shown?.fileMap, picked, shown?.map, shown?.map || session?.loading]
    const icons = ['Map', 'MapPin', 'Crosshairs', 'Eject'] as const
    return names.map((name, i) => ({
      label: t('GPARAM_ViewportPreview_' + name),
      tip: t('GPARAM_ViewportPreview_' + name + '_TT'),
      icon: icons[i]!,
      disabled: !enabled[i] || view.id === undefined,
      onselect: run[i]!,
    }))
  }
  function options(): MenuAction[] {
    return switches.map(([key, text, fallback]) => {
      const checked = settings.values[key] ?? fallback
      return {
        label: t('GPARAM_ViewportPreview_' + text),
        tip: t('GPARAM_ViewportPreview_' + text + '_TT'),
        checked,
        onselect: () => settings.set({ [key]: !checked }),
      }
    })
  }
  const quick = () => actions().filter((_, index) => index !== 1)
  const panel = () => openTool('gparam/preview')
  function menu(): MenuItem[] {
    return [
      ...quick(),
      '-',
      ...options(),
      '-',
      { label: t('GPARAM_ToolWindow_View_Toggle_ViewportPreview'), icon: 'MapSigns', onselect: panel },
    ]
  }
  return {
    api,
    load,
    actions,
    options,
    quick,
    menu,
    panel,
    get shown() {
      return shown
    },
    get loading() {
      return session?.loading?.map
    },
  }
}

export function finish(viewport: number) {
  const session = sessions.get(viewport)
  const requested = session?.loading
  return () => {
    if (session && session.loading === requested) session.loading = undefined
  }
}
