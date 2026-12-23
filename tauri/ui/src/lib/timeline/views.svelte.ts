/** Zoom and place, kept for each key as long as the timeline is there. */
import { SvelteMap } from 'svelte/reactivity'
import { clampView, follow, isAll, pan, stay, zoomAt, type Span, type View } from './axis'

export interface ViewOptions {
  key: () => string
  extent: () => Span
  /** Of the track, in pixels. */
  width: () => number
  /** How wide a frame is at first, in pixels. Undefined: everything is shown. */
  frameWidth: () => number | undefined
}

/** What the user has chosen of a view. */
interface Place {
  start: number
  /** Only once there was a zoom. Until then frames are as wide as the editor says, whatever the width of the track. */
  span?: number
  /** `frameWidth` at that time. When that setting changes, the zoom stays and not the span, as in C#. */
  wide?: number
}

/** Stays everything when the extent changes. */
const ALL: Place = { start: -Infinity, span: Infinity }

export function viewsOf({ key, extent, width, frameWidth }: ViewOptions) {
  const places = new SvelteMap<string, Place>()
  /** How far each is scrolled down. */
  const tops = new Map<string, number>()
  /** How much closer than `frameWidth` the user has come. What is shown for the first time begins with it. */
  let closer = 1
  /** The same for what was shown already and not zoomed: a zoom elsewhere doesn't change it, as in C#. */
  const zooms = new Map<string, number>()
  function zoomOf(key: string) {
    if (!zooms.has(key)) zooms.set(key, closer)
    return zooms.get(key)!
  }
  /** The view didn't stop at the playhead, because the user went elsewhere. */
  let away = false
  /** During a drag, whatever happens to the extent. */
  let held = $state.raw<{ key: string; view: View }>()

  const view = $derived.by(() => {
    if (held?.key === key()) return held.view
    const wide = frameWidth()
    const at = places.get(key())
    let span = Infinity
    if (at?.span) span = at.span * (at.wide && wide ? at.wide / wide : 1)
    else if (wide && width()) span = width() / (wide * zoomOf(key()))
    return at ? stay({ start: at.start, span }, extent()) : clampView({ start: extent().start, span }, extent())
  })

  function keep(next: View) {
    const [wide, zoomed] = [frameWidth(), next.span !== view.span]
    if (zoomed && wide && width()) closer = width() / next.span / wide
    const { start, span } = next
    const place = zoomed || places.get(key())?.span ? { start, span, wide } : { start }
    places.set(key(), isAll(next, extent()) ? ALL : place)
    if (held) held = { key: key(), view: next }
  }

  /** By the user, not by following the playhead. */
  function set(next: View) {
    away = true
    // At its limits a zoom or pan does nothing, so nothing was chosen
    if (next.start !== view.start || next.span !== view.span) keep(next)
  }

  return {
    get now() {
      return view
    },
    set,
    zoom: (at: number, factor: number) => set(zoomAt(view, at, factor, extent())),
    pan: (by: number) => set(pan(view, by, extent())),
    /** During a drag the picture must hold still. Returns what lets go of it again. */
    hold(): () => void {
      const [own, first, all] = [key(), view, isAll(view, extent())]
      held = { key: own, view: first }
      return () => {
        held = undefined
        // Nor may it jump afterwards, when there is more on the left than before
        if (!all && !places.has(own)) places.set(own, { start: first.start })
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
