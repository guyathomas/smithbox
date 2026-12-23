/** Zoom and place, kept for each key as long as the timeline is there. */
import { SvelteMap } from 'svelte/reactivity'
import { clampView, fit, follow, isAll, pan, stay, zoomAt, type Span, type View } from './axis'

/** Stays everything when the extent changes. */
const ALL: View = { start: -Infinity, span: Infinity }

export interface ViewOptions {
  key: () => string
  extent: () => Span
  /** Of the track, in pixels. */
  width: () => number
  /** How wide a frame is at first, in pixels. Undefined: everything is shown. */
  frameWidth: () => number | undefined
}

export function viewsOf({ key, extent, width, frameWidth }: ViewOptions) {
  const kept = new SvelteMap<string, View>()
  /** How far each is scrolled down. */
  const tops = new Map<string, number>()
  /** Pixels for a frame, as last chosen by the user. */
  let chosen: number | undefined
  /** The view didn't stop at the playhead, because the user went elsewhere. */
  let away = false

  const view = $derived.by(() => {
    const own = kept.get(key())
    if (own) return stay(own, extent())
    const wide = frameWidth()
    if (!wide || !width()) return fit(extent())
    return clampView({ start: extent().start, span: width() / (chosen ?? wide) }, extent())
  })

  const keep = (next: View) => kept.set(key(), isAll(next, extent()) ? ALL : next)

  /** By the user, not by following the playhead. */
  function set(next: View) {
    keep(next)
    away = true
    if (width()) chosen = width() / next.span
  }

  return {
    get now() {
      return view
    },
    set,
    zoom: (at: number, factor: number) => set(zoomAt(view, at, factor, extent())),
    pan: (by: number) => set(pan(view, by, extent())),
    /** Without what follows the extent: during a drag the picture must hold still. Returns what lets go of it again. */
    hold(): () => void {
      const [own, was] = [key(), kept.get(key())]
      const held = view
      kept.set(own, held)
      return () => {
        if (kept.get(own) !== held || was === held) return
        if (was) kept.set(own, was)
        else kept.delete(own)
      }
    },
    /** While playing. After the user went elsewhere, only once the playhead is in sight again. */
    follow(at: number) {
      const next = follow(view, at, extent())
      if (next === view) away = false
      else if (!away) keep(next)
    },
    /** It begins to play. */
    attend() {
      away = false
    },
    get top() {
      return tops.get(key()) ?? 0
    },
    set top(value: number) {
      tops.set(key(), value)
    },
  }
}
