import type { Attachment } from 'svelte/attachments'
import { newId } from './focus'
import { place } from './place'

export interface TooltipOptions {
  text: string
  /** As the user reads it: `Ctrl+S`. */
  shortcut?: string
  /** For long texts, as WideTooltip in the C#. */
  wide?: boolean
}

const DELAY = 400
let box: HTMLElement | undefined
let owner: HTMLElement | undefined
let timer: ReturnType<typeof setTimeout> | undefined

function show(element: HTMLElement, { text, shortcut, wide }: TooltipOptions) {
  hide()
  // A component around the element may have no box of its own
  const anchor = element.getClientRects().length ? element : element.firstElementChild
  if (!element.isConnected || !anchor) return
  box = document.createElement('div')
  box.id = newId('tooltip')
  box.className = 'kit-popup'
  box.role = 'tooltip'
  box.popover = 'manual'
  Object.assign(box.style, {
    maxWidth: wide ? '57rem' : '32rem',
    padding: '0.3rem 0.5rem',
    whiteSpace: 'pre-wrap',
    pointerEvents: 'none',
  })
  box.textContent = shortcut ? `${text}\n(${shortcut})` : text
  document.body.append(box)
  box.showPopover()
  place(box, anchor.getBoundingClientRect(), 'below')
  owner = element
  element.setAttribute('aria-describedby', box.id)
}

function hide() {
  clearTimeout(timer)
  box?.remove()
  owner?.removeAttribute('aria-describedby')
  box = owner = undefined
}

document.addEventListener('keydown', hide, true)
document.addEventListener('pointerdown', hide, true)
document.addEventListener('scroll', hide, true)

/** `{@attach tooltip('Saves the file.')}`. Also shown when the element gets the focus by keyboard. */
export function tooltip(what: string | TooltipOptions | undefined): Attachment<HTMLElement> {
  return (element) => {
    const options = typeof what === 'string' ? { text: what } : what
    if (!options?.text) return
    const later = () => {
      clearTimeout(timer)
      timer = setTimeout(() => show(element, options), DELAY)
    }
    const focus = (event: Event) => {
      if ((event.target as Element).matches(':focus-visible')) later()
    }
    const events = { pointerenter: later, pointerleave: hide, focusin: focus, focusout: hide }
    for (const [name, handle] of Object.entries(events)) element.addEventListener(name, handle)
    // The text changed while it is shown
    if (owner === element) show(element, options)
    return () => {
      for (const [name, handle] of Object.entries(events)) element.removeEventListener(name, handle)
      // With a new text the attachment is made again right after this
      queueMicrotask(() => {
        if (owner && !owner.isConnected) hide()
      })
    }
  }
}
