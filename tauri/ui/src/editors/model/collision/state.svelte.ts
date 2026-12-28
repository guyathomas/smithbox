import { tick, untrack } from 'svelte'
import { ApiError, resource, type Task } from '$lib/api'
import { hasText, t } from '$lib/kit'
import { settingsOf } from '$lib/shell'
import { isOf, run, useModels } from '../ui/shared.svelte'
import type { Action, Display, Layer, Page } from '../../../bindings/ed-model/collision'

const key = (id: string) => 'MODEL_CollisionTool_' + id
export const l = (id: string, ...args: unknown[]) => t(key(id), ...args)
export const tip = (id: string) => (hasText(key(id + '_TT')) ? l(id + '_TT') : undefined)
export const m = (id: string, ...args: unknown[]) => t('MAP_CollisionEditor_' + id, ...args)
export const mt = (id: string) => (hasText('MAP_CollisionEditor_' + id + '_TT') ? m(id + '_TT') : undefined)
export const label = (layer: Layer) => t('MAP_MapCollisionEditType_' + layer)
export type Tab = 'Edit' | 'Material' | 'Create' | 'Remap'
export type Panel = {
  page: Page
  send: (action: Action) => Promise<boolean>
  update: (patch: Partial<Display>) => Promise<boolean>
  busy: boolean
}

export function useCollision() {
  const { api, view } = useModels()
  const prefs = settingsOf([
    'ModelEditor_CollisionTool_Layer',
    'ModelEditor_ViewLowCollision',
    'ModelEditor_ViewHighCollision',
  ])
  const state = resource(
    async () => {
      const id = view.view
      const subject = await api.call('model/view/state', { view: id })
      const page = subject.model && !subject.loading ? await api.call('model/collision/page', { view: id }) : null
      return { id, subject, page }
    },
    {
      outdated: (event) => isOf(event, api.id, view.view) || (event.kind === 'doc-changed' && event.project === api.id),
    },
  )
  const data = $derived(state.value?.id === view.view ? state.value : undefined)
  const model = $derived(data?.subject.model)
  const currentId = $derived(model?.model)
  const page = $derived(model && data?.page?.id === model.model ? data.page : undefined)
  let pending = $state.raw<Task<unknown>>()
  const busy = $derived(!!pending || state.loading)
  let failed = $state.raw<ApiError>()
  let attempted = $state<number>()
  let message = $state('')
  let tab = $state<Tab>('Edit')
  const showing = $derived(
    (prefs.values.ModelEditor_ViewLowCollision ?? true) || (prefs.values.ModelEditor_ViewHighCollision ?? false),
  )
  const preferred = $derived(prefs.values.ModelEditor_CollisionTool_Layer === 1 ? 'High' : 'Low')

  $effect(() => {
    const id = view.view
    return () =>
      untrack(() => {
        if (pending) run(pending.cancel())
        pending = undefined
        failed = undefined
        message = ''
        attempted = undefined
        tab = 'Edit'
        void api.call('model/collision/hide', { view: id }).catch(() => {})
      })
  })

  const retry = () => {
    attempted = undefined
    failed = undefined
    state.refresh()
  }

  async function finish(task: Task<unknown>) {
    if (pending !== task) return
    // Even a tab switch publishes a new collision version. Keep the old page inert
    // until the refresh effect has started loading the replacement.
    state.refresh()
    await tick()
    if (pending === task) pending = undefined
  }

  async function send(action: Action) {
    if (!page || busy) return false
    const previous = page
    const task = api.startTask('model/collision/action', { view: view.view, version: page.version, action })
    pending = task
    failed = undefined
    if (action.kind !== 'Preview' && action.kind !== 'Display') message = ''
    try {
      const report = await task.done
      if (task !== pending) return false
      if (action.kind === 'Commit') {
        message = l(
          'Committed',
          previous.layers
            .filter((v) => v.moved || v.painted)
            .map((v) => v.name)
            .join(', '),
        )
      } else if (action.kind === 'Create') {
        const names = action.targets
          .map((target) => previous.layers.find((v) => v.layer === target.layer)?.name)
          .join(', ')
        message = l('Created', report.faces, names)
        if (report.template) message += ' ' + l('Create_Template_Used', report.template, names)
      } else if (action.kind === 'Remap') {
        message = l('Remap_Done', report.faces, action.from, action.to)
      }
      return true
    } catch (error) {
      if (task === pending) failed = ApiError.from(error)
      return false
    } finally {
      await finish(task)
    }
  }

  async function update(patch: Partial<Display>) {
    if (!page) return false
    const result = await send({ kind: 'Display', display: { ...page.display, ...patch } })
    if (result && patch.layer !== undefined)
      prefs.set({ ModelEditor_CollisionTool_Layer: patch.layer === 'High' ? 1 : 0 })
    return result
  }

  async function choose(wanted: Tab) {
    if (tab === wanted) return
    if (await update({ mode: 'Off', materials: wanted === 'Material', create: wanted === 'Create' })) {
      tab = wanted
      message = ''
    }
  }

  $effect(() => {
    if (!model || data?.subject.loading || busy) return
    if (page) {
      attempted = undefined
      return
    }
    if (attempted === model.model) return
    const id = model.model
    attempted = id
    const task = api.startTask('model/collision/open', { view: view.view, id, layer: preferred })
    pending = task
    failed = undefined
    task.done
      .catch((error) => {
        if (pending === task) failed = ApiError.from(error)
      })
      .finally(() => finish(task))
  })

  $effect(() => {
    const id = currentId
    untrack(() => {
      tab = page?.id === id && page?.display.create ? 'Create' : page?.display.materials ? 'Material' : 'Edit'
      message = ''
    })
  })

  const show = (visible: boolean) =>
    prefs.set({ ModelEditor_ViewLowCollision: visible, ModelEditor_ViewHighCollision: visible })

  return {
    send,
    update,
    choose,
    retry,
    show,
    get page() {
      return page
    },
    get tab() {
      return tab
    },
    get model() {
      return model
    },
    get error() {
      return failed ?? state.error
    },
    get message() {
      return message
    },
    get showing() {
      return showing
    },
    get busy() {
      return busy
    },
  }
}
