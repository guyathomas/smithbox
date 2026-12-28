import { untrack } from 'svelte'
import { ApiError, onEvent, resource, type Task } from '$lib/api'
import { hasText, t } from '$lib/kit'
import { settingsOf } from '$lib/shell'
import { isOf, run, useMaps } from '../../map/ui/shared.svelte'
import { collisionChoices } from '../../map/ui/viewport-filters'
import type { Action, Created, CreatePreview, Display, Layer, Page, Tab } from '../../../bindings/ed-maptools/collision'

const key = (id: string) => 'MAP_CollisionEditor_' + id
export const c = (id: string, ...args: unknown[]) => t(key(id), ...args)
export const tip = (id: string) => (hasText(key(id + '_TT')) ? c(id + '_TT') : undefined)
export const label = (layer: Layer) => t('MAP_MapCollisionEditType_' + layer)
export const layers: Layer[] = ['Low', 'High', 'FallProtection']
export const tabKey = (tab: string) => 'Tab_' + tab
export const help = (tab: string) =>
  [tab === 'Edit' ? 'Description' : tab + '_Description', tab === 'Cleanup' ? 'Cleanup_Help' : 'Help_' + tab]
    .filter((id) => hasText(key(id)))
    .map((id) => c(id))

export type Panel = {
  page: Page
  send: (action: Action) => Promise<boolean>
  update: (patch: Partial<Display>) => Promise<boolean>
}

export function useCollision() {
  const { api, view } = useMaps()
  const prefs = settingsOf([
    'MapEditor_CollisionEditor_Layer',
    'MapEditor_CollisionEditor_Material_Overlay',
    'MapEditor_CollisionEditor_Material_Overlay_Alpha',
    'MapEditor_Display_High_Collision',
    'MapEditor_Display_Low_Collision',
    'MapEditor_Display_FallProtection_Collision',
    'CurrentHavokCollisionType',
    'MapEditor_BasicFilter_Collision',
    'MapEditor_ModelLoad_Collisions',
    'MapEditor_SkipHavokLoad',
  ])
  const config = $derived(prefs.values)
  let pending = $state.raw<Task<unknown>>()
  let created = $state.raw<Created>()
  let failed = $state.raw<ApiError>()
  let tried = $state<number>()
  let chosen = $state<Tab>('Edit')
  let status = $state('')
  let wrote = $state(false)

  const resourcePage = resource(
    async () => {
      const id = view.view
      return { id, page: await api.call('map/collision/page', { view: id }) }
    },
    {
      outdated: (event) =>
        isOf(event, api.id, view.view) ||
        (event.kind === 'doc-changed' && event.project === api.id) ||
        (event.kind === 'settings-changed' &&
          (!event.keys.length ||
            event.keys.some(
              (k) =>
                k.startsWith('MapEditor_Display_') ||
                k.startsWith('MapEditor_BasicFilter_') ||
                k === 'MapEditor_ModelLoad_Collisions' ||
                k === 'MapEditor_SkipHavokLoad',
            ))),
    },
  )
  const page = $derived(resourcePage.value?.id === view.view ? resourcePage.value.page : undefined)

  $effect(() => {
    const id = view.view
    return () =>
      untrack(() => {
        if (pending) run(pending.cancel())
        pending = undefined
        failed = undefined
        tried = undefined
        chosen = 'Edit'
        status = ''
        wrote = false
        created = undefined
        void api.call('map/collision/hide', { view: id }).catch(() => {})
      })
  })

  async function create(plan: CreatePreview) {
    if (!page || pending || page.stale || page.display.tab !== 'Create') return
    const task = api.startTask('map/collision/create', {
      view: view.view,
      version: page.version,
      token: plan.token,
      overwrite: plan.overwrite,
    })
    pending = task
    failed = undefined
    created = undefined
    try {
      const result = await task.done
      if (pending !== task) return
      created = result
      status = c(plan.overwrite ? 'Overwritten' : 'Created', result.files.join(', '), result.triangles)
      if (result.walls) {
        const walls = result.walls
        status +=
          ' ' +
          (walls.bodies
            ? c(
                'Create_Fall_Generated',
                result.files.find((name) => name.startsWith('f')),
                walls.kept,
                walls.bodies,
              )
            : c('Create_Fall_None'))
      }
      wrote = true
    } catch (error) {
      if (pending === task) {
        const reason = ApiError.from(error)
        if (reason.code !== 'Cancelled') failed = reason
      }
    } finally {
      if (pending === task) {
        pending = undefined
        tried = undefined
        resourcePage.refresh()
      }
    }
  }

  async function send(action: Action) {
    if (!page || pending) return false
    const previous = page
    const task = api.startTask('map/collision/action', { view: view.view, version: page.version, action })
    pending = task
    failed = undefined
    try {
      const files = await task.done
      if (pending !== task) return false
      if (action.kind === 'Display') chosen = action.display.tab
      tried = undefined
      if (files.length || action.kind === 'Discard') {
        created = undefined
        status =
          action.kind === 'Discard'
            ? c('Discarded')
            : action.kind === 'Cleanup'
              ? action.cleanup.selected === null
                ? c('Cleanup_Removed', files.length, previous.maps.find((m) => m.id === action.cleanup.map)?.name ?? '')
                : c(
                    'Cleanup_High_Deleted',
                    files[0],
                    previous.maps.find((m) => m.id === action.cleanup.map)?.name ?? '',
                  )
              : action.kind === 'Commit'
                ? c('Committed', previous.pending.map((f) => f.name).join(', '))
                : files.join(', ')
        wrote = files.length > 0
      } else if (action.kind === 'Stroke' || action.kind === 'Material') {
        created = undefined
        status = ''
        wrote = false
      }
      return true
    } catch (error) {
      if (pending === task) {
        const reason = ApiError.from(error)
        if (reason.code !== 'Cancelled') failed = reason
      }
      return false
    } finally {
      if (pending === task) {
        pending = undefined
        resourcePage.refresh()
      }
    }
  }

  async function update(patch: Partial<Display>) {
    if (!page) return false
    const ok = await send({ kind: 'Display', display: { ...page.display, ...patch } })
    if (ok && (patch.layer !== undefined || patch.opacity !== undefined || patch.overlay !== undefined)) {
      prefs.set({
        ...(patch.layer !== undefined && { MapEditor_CollisionEditor_Layer: layers.indexOf(patch.layer) }),
        ...(patch.opacity !== undefined && { MapEditor_CollisionEditor_Material_Overlay_Alpha: patch.opacity }),
        ...(patch.overlay !== undefined && { MapEditor_CollisionEditor_Material_Overlay: patch.overlay }),
      })
    }
    return ok
  }

  $effect(() => {
    if (!page || page.unavailable || resourcePage.loading || pending || tried === page.version) return
    if (!page.version) {
      if (config.MapEditor_CollisionEditor_Layer === undefined) return
      const layer = layers[config.MapEditor_CollisionEditor_Layer ?? 0] ?? 'Low'
      tried = 0
      const display: Display = {
        ...page.display,
        tab: chosen,
        mode: 'Off',
        layer: page.layers.includes(layer) ? layer : 'Low',
        overlay: config.MapEditor_CollisionEditor_Material_Overlay ?? true,
        opacity: config.MapEditor_CollisionEditor_Material_Overlay_Alpha ?? 55,
      }
      untrack(() => void send({ kind: 'Display', display }))
    } else if (page.stale) {
      tried = page.version
      untrack(() => void send({ kind: 'Refresh' }))
    }
  })

  $effect(() =>
    onEvent('viewport-changed', (event) => {
      if (event.change === 'Loads') resourcePage.refresh()
    }),
  )

  function retry() {
    tried = undefined
    failed = undefined
    resourcePage.refresh()
  }

  return {
    send,
    create,
    get created() {
      return created
    },
    update,
    retry,
    get page() {
      return page
    },
    get busy() {
      return !!pending
    },
    get error() {
      return failed ?? resourcePage.error
    },
    get status() {
      return status
    },
    get wrote() {
      return wrote
    },
    get visible() {
      return config.MapEditor_BasicFilter_Collision ?? true
    },
    show(value: boolean) {
      return prefs.set({ MapEditor_BasicFilter_Collision: value })
    },
    showLayer(layer: Layer) {
      if (!page) return
      const choice = collisionChoices(page.layers, config).find((item) => item.layer === layer)
      if (choice?.change && !choice.checked) prefs.set(choice.change)
    },
    load() {
      return prefs.set({ MapEditor_ModelLoad_Collisions: true, MapEditor_SkipHavokLoad: false })
    },
  }
}

export { useBindings } from '$lib/collision/bindings.svelte'
