/**
 * Dragging with pointer events. HTML5 drag and drop doesn't work in the program's window on Windows, so nothing may use
 * the `draggable` attribute (architecture/ui.md §3).
 */
import type { Attachment } from 'svelte/attachments'
import { isTextEntry } from './focus'
import { endPress } from './steady'

export interface DragMove {
  /** The way from where the button went down, in pixels. */
  dx: number
  dy: number
  /** Where the pointer is. */
  x: number
  y: number
  event: PointerEvent
}

export interface DragData {
  /** What the drop zones get. */
  data: unknown
  /** Shown beside the pointer. */
  label: string
}

export interface DragOptions {
  /** How far the pointer moves before it is a drag and not a click. */
  threshold?: number
  /** The pointer everywhere during the drag. */
  cursor?: string
  /** False when nothing can be dragged from here. */
  start?: (event: PointerEvent) => boolean | void
  /** Something to carry to a `drop` zone. Undefined: this drag carries nothing. */
  data?: (event: PointerEvent) => DragData | undefined
  move?: (move: DragMove) => void
  /** The button was let go. */
  end?: (move: DragMove) => void
  /** Escape, or the drag was broken off. Everything `move` did has to be taken back. */
  cancel?: () => void
}

export interface DropPlace {
  x: number
  y: number
}

export interface DropOptions {
  /** Whether it can be dropped here. Called on every move, so it may show the place. */
  over: (data: unknown, place: DropPlace) => boolean
  /** The drag left, or it is over. */
  leave?: () => void
  drop: (data: unknown, place: DropPlace) => void
}

const zones = new WeakMap<Element, DropOptions>()
/** Presses that something inside has taken. */
const taken = new WeakSet<Event>()

/** Something can be dropped on this element: `{@attach drop({ over, drop })}`. */
export function drop(options: DropOptions): Attachment<HTMLElement> {
  return (element) => {
    zones.set(element, options)
    return () => {
      if (zones.get(element) === options) zones.delete(element)
    }
  }
}

/**
 * Makes an element draggable: `{@attach drag({ move, end, cancel })}`. For the rows of a virtual list attach it to the list:
 * a row that scrolls away takes its drag with it.
 */
export function drag(options: DragOptions): Attachment<HTMLElement> {
  return (element) => {
    let stop: (() => void) | undefined
    const down = (event: PointerEvent) => {
      if (event.button !== 0 || !event.isPrimary || stop || taken.has(event)) return
      const control = (event.target as Element).closest('input, textarea, select, button, a, [contenteditable]')
      if (control && control !== element && element.contains(control)) return
      if (options.start?.(event) === false) return
      taken.add(event)
      if (options.data && !isTextEntry(element)) keepFocus(event.target as Element)
      stop = follow(element, options, event, () => (stop = undefined))
    }
    element.addEventListener('pointerdown', down)
    return () => {
      element.removeEventListener('pointerdown', down)
      stop?.()
    }
  }
}

/**
 * WebKit puts the text cursor into every field that the pointer enters while the button is down, and the field then has the
 * focus. Only a press without its default action stops that, so the focus is moved here as the press would have done it.
 */
function keepFocus(pressed: Element) {
  const press = (event: MouseEvent) => {
    event.preventDefault()
    const home = pressed.closest<HTMLElement>('[tabindex], a[href], button')
    if (home) home.focus({ preventScroll: true, focusVisible: false } as FocusOptions)
    else if (document.activeElement instanceof HTMLElement) document.activeElement.blur()
  }
  window.addEventListener('mousedown', press, { once: true })
  // A finger or a pen may send no such event
  window.addEventListener('pointerup', () => window.removeEventListener('mousedown', press), {
    once: true,
    capture: true,
  })
}

/** Until the button is let go. Returns what breaks it off. */
function follow(element: HTMLElement, options: DragOptions, first: PointerEvent, over: () => void): () => void {
  const { threshold = 4, cursor } = options
  let moving = false
  let last: DragMove = { dx: 0, dy: 0, x: first.clientX, y: first.clientY, event: first }
  let carried: DragData | undefined
  let ghost: HTMLElement | undefined
  let zone: DropOptions | undefined
  let frame = 0

  function begin() {
    moving = true
    endPress()
    carried = options.data?.(first)
    // The pointer stays with this element also outside the window
    if (element.isConnected) element.setPointerCapture(first.pointerId)
    document.documentElement.style.cursor = cursor ?? (carried ? 'grabbing' : '')
    document.body.style.pointerEvents = carried || !cursor ? '' : 'none'
    getSelection()?.removeAllRanges()
    if (carried) {
      ghost = document.createElement('div')
      ghost.className = 'kit-popup'
      ghost.popover = 'manual'
      Object.assign(ghost.style, { padding: '0.15rem 0.5rem', pointerEvents: 'none' })
      ghost.textContent = carried.label
      document.body.append(ghost)
      ghost.showPopover()
      frame = requestAnimationFrame(scroll)
    }
  }

  function look() {
    if (!carried || !ghost) return
    const place = { x: last.x, y: last.y }
    let found: DropOptions | undefined
    for (let at = document.elementFromPoint(place.x, place.y); at && !found; at = at.parentElement) {
      const here = zones.get(at)
      if (here?.over(carried.data, place)) found = here
    }
    if (zone && zone !== found) zone.leave?.()
    zone = found
    Object.assign(ghost.style, {
      left: `${place.x + 12}px`,
      top: `${place.y + 8}px`,
      opacity: zone ? '1' : '0.5',
    })
  }

  /** Near the edge of a list it scrolls. */
  function scroll() {
    frame = requestAnimationFrame(scroll)
    const edge = 28
    for (let at = document.elementFromPoint(last.x, last.y); at; at = at.parentElement) {
      if (at.scrollHeight <= at.clientHeight || !/auto|scroll/.test(getComputedStyle(at).overflowY)) continue
      const { top, bottom } = at.getBoundingClientRect()
      const by = last.y < top + edge ? last.y - top - edge : last.y > bottom - edge ? last.y - bottom + edge : 0
      if (!by) return
      const before = at.scrollTop
      at.scrollTop += by / 2
      if (at.scrollTop !== before) look()
      return
    }
  }

  const move = (event: PointerEvent) => {
    if (event.pointerId !== first.pointerId) return
    const dx = event.clientX - first.clientX
    const dy = event.clientY - first.clientY
    if (!moving && Math.hypot(dx, dy) < threshold) return
    // The button went up where nobody saw it
    if (event.buttons === 0) return cancel()
    last = { dx, dy, x: event.clientX, y: event.clientY, event }
    if (!moving) begin()
    options.move?.(last)
    look()
  }

  const up = (event: PointerEvent) => {
    if (event.pointerId !== first.pointerId) return
    if (!moving) return finish()
    last = {
      dx: event.clientX - first.clientX,
      dy: event.clientY - first.clientY,
      x: event.clientX,
      y: event.clientY,
      event,
    }
    look()
    const target = zone
    const data = carried?.data
    const at = last
    // The end of a drag is no click
    const click = (event: Event) => event.stopPropagation()
    window.addEventListener('click', click, true)
    setTimeout(() => window.removeEventListener('click', click, true))
    finish()
    options.end?.(at)
    target?.drop(data, { x: at.x, y: at.y })
  }

  const key = (event: KeyboardEvent) => {
    if (!moving) return
    // No shortcut acts during a drag
    event.preventDefault()
    event.stopImmediatePropagation()
    if (event.key === 'Escape') cancel()
  }

  function cancel() {
    const was = moving
    finish()
    if (was) options.cancel?.()
  }

  const broken = (event: PointerEvent) => {
    if (event.pointerId === first.pointerId) cancel()
  }

  function finish() {
    zone?.leave?.()
    zone = undefined
    cancelAnimationFrame(frame)
    ghost?.remove()
    ghost = undefined
    if (moving) document.documentElement.style.cursor = document.body.style.pointerEvents = ''
    moving = false
    window.removeEventListener('pointermove', move, true)
    window.removeEventListener('pointerup', up, true)
    window.removeEventListener('pointercancel', broken, true)
    window.removeEventListener('keydown', key, true)
    window.removeEventListener('blur', cancel)
    over()
  }

  window.addEventListener('pointermove', move, true)
  window.addEventListener('pointerup', up, true)
  window.addEventListener('pointercancel', broken, true)
  window.addEventListener('keydown', key, true)
  window.addEventListener('blur', cancel)
  return cancel
}
