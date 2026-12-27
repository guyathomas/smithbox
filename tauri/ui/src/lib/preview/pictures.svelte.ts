import { onDestroy } from 'svelte'
import { SvelteMap } from 'svelte/reactivity'
import { ApiError, onAnyEvent, useProject } from '$lib/api'
import { latest } from '$lib/kit'
import { newId } from '$lib/kit/focus'
import type { ModelToPreview } from '../../bindings/ed-preview/model_previews'

export interface ShownPicture {
  /** Undefined while there is none. */
  url?: string
  /** Why there won't be one. */
  reason?: string
}

export const keyOf = ({ id, kind, map }: ModelToPreview) => [kind, id, map ?? ''].join('|').toLowerCase()

/**
 * The pictures of the models that a browser shows. The program draws what was asked for last, so `show` is called with all
 * that is near whenever that changes. Call it while a component is made.
 */
export function modelPictures() {
  const api = useProject()
  const browser = newId('models')
  const shown = new SvelteMap<string, ShownPicture>()
  /** Which picture of a model is here. One that is drawn again has another number. */
  const numbers = new Map<string, number>()
  let models: ModelToPreview[] = []
  let isOver = false
  /** Why nothing can be drawn, such as without a graphics card. */
  let error = $state.raw<ApiError>()

  function drop(key: string) {
    const url = shown.get(key)?.url
    if (url) URL.revokeObjectURL(url)
    shown.delete(key)
    numbers.delete(key)
  }

  async function load(model: ModelToPreview, number: number) {
    const key = keyOf(model)
    numbers.set(key, number)
    const bytes = await api.bytes('preview/models/picture', model)
    // Another one is asked for, or it is no longer near
    if (isOver || numbers.get(key) !== number) return
    if (!bytes.byteLength) return void numbers.delete(key)
    const url = URL.createObjectURL(new Blob([bytes], { type: 'image/png' }))
    const before = shown.get(key)?.url
    shown.set(key, { url })
    if (before) URL.revokeObjectURL(before)
  }

  const ask = latest(async () => {
    const asked = models
    const answer = await api
      .startTask('preview/models/show', { browser, models: asked })
      .done.catch((reason: unknown) => {
        error = ApiError.from(reason)
      })
    if (isOver || !answer) return
    error = undefined
    const near = new Set(asked.map(keyOf))
    for (const key of new Set([...shown.keys(), ...numbers.keys()])) if (!near.has(key)) drop(key)
    const loads = asked.map((model, index) => {
      const key = keyOf(model)
      const state = answer[index]
      if (state?.state === 'ready') return numbers.get(key) === state.number ? undefined : load(model, state.number)
      // The old picture stays until the new one is there
      if (state?.state !== 'unavailable') return undefined
      drop(key)
      shown.set(key, { reason: state.reason })
      return undefined
    })
    await Promise.all(loads)
  })
  const again = () => ask.call()

  const stop = onAnyEvent((event) => {
    if (event.kind === 'previews-changed' && event.project === api.id && models.length) again()
  })
  onDestroy(() => {
    isOver = true
    stop()
    ask.clear()
    for (const key of [...shown.keys()]) drop(key)
    // So that nothing is drawn for it any more. The project can be closed already.
    void api.startTask('preview/models/show', { browser, models: [] }).done.catch(() => undefined)
  })

  return {
    get error() {
      return error
    },
    again,
    of: (model: ModelToPreview): ShownPicture => shown.get(keyOf(model)) ?? {},
    show(next: ModelToPreview[]) {
      models = next
      again()
    },
    /** Draws all of them again, for models that have changed. */
    refresh: () => api.call('preview/models/clear', null),
  }
}

/** What is on screen first, and then what is nearest to it. */
export function nearby<T>(items: readonly T[], first: number, last: number, count = 50): T[] {
  if (last <= first) return []
  const near = items.slice(first, last)
  for (let offset = 0; offset < count; offset++) {
    if (last + offset < items.length) near.push(items[last + offset]!)
    if (first - offset > 0) near.push(items[first - offset - 1]!)
  }
  return near
}
