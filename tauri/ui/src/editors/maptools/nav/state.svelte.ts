import { untrack } from 'svelte'
import { ApiError, onEvent, resource, type Task } from '$lib/api'
import { hasText, t } from '$lib/kit'
import type { Action, Display, Game, Page, Search, Scope } from '../../../bindings/ed-maptools/nav'
import { isOf, run, useMaps } from '../../map/ui/shared.svelte'
import { openNavigationPanel } from './filter'

export const c = (key: string, ...args: unknown[]) => t('MAP_Navigation_' + key, ...args)
export const tip = (key: string) => (hasText('MAP_Navigation_' + key + '_TT') ? c(key + '_TT') : undefined)
export const hex = (n: number, digits = 8) => (n >>> 0).toString(16).toUpperCase().padStart(digits, '0')
export const modelId = (id: number) => String(id).padStart(6, '0')
export const point = (p: number[]) => p.map((n) => n.toFixed(3)).join(', ')

export function parseHex(text: string, digits = 8) {
  const value = text.trim().replace(/^0x/i, '')
  if (value.length > digits || !/^[a-f0-9]+$/i.test(value)) throw new Error(c('Paint_Value_TT'))
  return parseInt(value, 16)
}

export function bitText(value: number, names: [number, string][]) {
  const bits = []
  for (let i = 0; i < 32; i++) {
    const bit = 2 ** i
    if (!(value & bit)) continue
    const pair = names.find(([b]) => b === bit)
    bits.push(pair ? c('Bit_' + pair[1]) : '0x' + hex(bit))
  }
  return bits.join(', ') || c('Legend_No_Flags')
}

export function tabs(game: Game) {
  if (game === 'Havok')
    return ['Overlay', 'Models', 'Regenerate', 'Edit', 'Stitch', 'Links', 'Gates', 'FaceData', 'Check']
  if (game === 'Ngp') return ['Overlay', 'Models', 'Regenerate', 'Edit', 'FaceData', 'Gates', 'Check']
  return ['Overlay', 'Models', 'Edit', 'FaceData', 'Entities', 'Graph', 'Check']
}

export const tabKey = (id: string) => 'Tab_' + (id === 'FaceData' ? 'Face_Data' : id)

export function help(tab: string) {
  const name = tab === 'Overlay' ? 'View' : tab === 'FaceData' ? 'Face_Data' : tab
  return [name + '_Description', 'Help_' + tab].filter((k) => hasText('MAP_Navigation_' + k)).map((k) => c(k))
}

export type Panel = {
  page: Page
  send: (action: Action) => Promise<boolean>
  update: (patch: Partial<Display>) => Promise<boolean>
}

export function useNavigation() {
  const { api, view } = useMaps()
  let pending = $state.raw<Task<unknown>>()
  let failed = $state.raw<ApiError>()
  let wanted = $state<number>()
  let retry = $state<number>()
  let redraw = $state(false)
  const result = resource(
    async () => {
      const id = view.view
      const maps = await api.call('map/navigation/maps', { view: id })
      const page = maps.selected !== null && !maps.stale ? await api.call('map/navigation/page', { view: id }) : null
      return { id, maps, page }
    },
    {
      outdated: (event) => isOf(event, api.id) || (event.kind === 'doc-changed' && event.project === api.id),
    },
  )
  const data = $derived(result.value?.id === view.view ? result.value : undefined)
  const maps = $derived(data?.maps)
  const choice = $derived(
    maps?.maps.find((m) => m.id === wanted) ??
      maps?.maps.find((m) => m.id === maps.selected) ??
      maps?.maps.find((m) => m.active) ??
      maps?.maps[0],
  )
  const page = $derived(data?.page?.map === choice?.id ? data?.page : null)

  $effect(() => {
    const id = view.view
    const leave = openNavigationPanel(api, id)
    return () => {
      untrack(() => {
        if (pending) run(pending.cancel())
        pending = undefined
        wanted = undefined
        retry = undefined
        failed = undefined
        leave()
      })
    }
  })

  async function wait(task: Task<unknown>) {
    failed = undefined
    pending = task
    try {
      await task.done
      return true
    } catch (e) {
      if (task === pending) {
        const error = ApiError.from(e)
        if (error.code !== 'Cancelled') failed = error
      }
      return false
    } finally {
      if (task === pending) {
        pending = undefined
        result.refresh()
      }
    }
  }

  async function load(map: number) {
    if (pending) return
    retry = undefined
    const id = view.view
    if (!(await wait(api.startTask('map/navigation/load', { view: id, map }))) && id === view.view) retry = map
  }

  function choose(id: number) {
    if (pending) return
    wanted = id
    retry = undefined
    failed = undefined
    if (!maps?.maps.find((m) => m.id === id)?.available) run(api.call('map/navigation/hide', { view: view.view }))
  }

  function send(action: Action): Promise<boolean> {
    if (!page || pending || page.version !== maps?.version) return Promise.resolve(false)
    return wait(api.startTask('map/navigation/action', { view: view.view, version: page.version, action }))
  }

  function update(patch: Partial<Display>) {
    return page ? send({ kind: 'Display', display: { ...page.display, ...patch } }) : Promise.resolve(false)
  }

  // A map edit, including undo and redo, invalidates the bank snapshot. Don't loop on a read error.
  $effect(() => {
    if (!choice?.available || !maps || result.loading || maps.loading || pending || retry === choice.id) return
    const map = choice.id
    if (maps.selected !== map || maps.stale) untrack(() => void load(map))
    else if (redraw && page?.display.shown) {
      redraw = false
      untrack(() => void send({ kind: 'Redraw' }))
    }
  })

  // Model bounds may appear after opening the overlay. Coalesce viewport load notifications.
  $effect(() =>
    onEvent('viewport-changed', (event) => {
      if (event.change !== 'Loads') return
      if (page?.game === 'Ngp') result.refresh()
      if (page?.display.shown && page.display.layers.includes('RuntimeCuts')) redraw = true
    }),
  )

  return {
    result,
    get maps() {
      return maps
    },
    get choice() {
      return choice
    },
    get page() {
      return page
    },
    get busy() {
      return !!pending
    },
    get error() {
      return failed ?? result.error
    },
    cancel() {
      if (pending) run(pending.cancel())
    },
    retry() {
      if (retry !== undefined) void load(retry)
      else {
        failed = undefined
        result.refresh()
      }
    },
    choose,
    update,
    send,
  }
}

export function useLegend(page: Page, value: number): Partial<Display> {
  if (page.game !== 'Ngp' || page.display.colourBy === 'Flags') return { paintOp: 'Set', paintValue: value }
  if (page.display.colourBy === 'Attributes')
    return value === 0
      ? { paintOp: 'RemoveAttributes', paintValue: 0x780 }
      : { paintOp: 'AddAttributes', paintValue: value }
  return { paintOp: page.display.colourBy, paintValue: value }
}

export function levelName(n: number) {
  n &= 7
  return n === 0
    ? c('Ngp_Level_None', n)
    : n === 7
      ? c('Ngp_Level_All', n)
      : c('Ngp_Level_Up_To', n, c('Ngp_Weight_' + n))
}

export function flags(page: Page, value: number, legend = false) {
  if (page.game === 'Nvm')
    return (
      page.faceBits
        .filter(([v]) => value & v)
        .map(([, k]) => k)
        .join(', ') || c('Nvm_Flags_None')
    )
  const type = c('Ngp_Type_' + page.ngpTypes[(value & 0x78) >> 3])
  const attributes =
    page.faceBits
      .filter(([v]) => value & v)
      .map(([, k]) => c('Ngp_Attribute_' + k))
      .join(', ') || c('Ngp_Attributes_None')
  if (legend) {
    switch (page.display.colourBy) {
      case 'Type':
        return type
      case 'Level':
        return levelName(value)
      case 'Attributes':
        return attributes
    }
  }
  return c('Ngp_Flags_Entry', hex(value, 3), type, value & 7, attributes)
}

export function stitchSearch(scope: Scope): Search {
  return { scope, neighbours: true, createNvcs: false, openOnly: true, separation: 0.1, step: 0.5, overlap: 0.02 }
}

export function useSources(version: () => number) {
  const { api, view } = useMaps()
  return resource(
    async () => {
      version()
      return api.call('map/navigation/sources', { view: view.view })
    },
    { outdated: (e) => isOf(e, api.id) || (e.kind === 'doc-changed' && e.project === api.id) },
  )
}
