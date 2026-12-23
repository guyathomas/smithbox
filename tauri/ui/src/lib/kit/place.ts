export type Side = 'below' | 'right'
/** A rectangle on the screen. For a point, all sides are the same. */
export type Anchor = Pick<DOMRect, 'left' | 'top' | 'right' | 'bottom'>

export const pointAnchor = (x: number, y: number): Anchor => ({ left: x, right: x, top: y, bottom: y })

const MARGIN = 4

/** Puts a popup beside its anchor: on the other side when there is more room, and always inside the window. */
export function place(popup: HTMLElement, anchor: Anchor, side: Side) {
  const { innerWidth: width, innerHeight: height } = window
  const scrolled = popup.scrollTop
  popup.style.maxHeight = ''
  popup.style.left = popup.style.top = '0'
  const own = popup.getBoundingClientRect()
  let left = anchor.left
  let top = anchor.bottom + 1
  let room = height - 2 * MARGIN
  if (side === 'below') {
    const below = height - MARGIN - top
    const above = anchor.top - 1 - MARGIN
    const flip = own.height > below && above > below
    room = Math.max(flip ? above : below, 60)
    if (flip) top = anchor.top - 1 - Math.min(own.height, room)
  } else {
    left = anchor.right
    if (left + own.width > width - MARGIN && anchor.left - own.width >= MARGIN) left = anchor.left - own.width
    top = anchor.top
  }
  // Only when it has to: a maximum of its own in the style sheet stays
  if (own.height > room) popup.style.maxHeight = `${room}px`
  const tall = Math.min(own.height, room)
  popup.style.left = `${Math.max(MARGIN, Math.min(left, width - MARGIN - own.width))}px`
  popup.style.top = `${Math.max(MARGIN, Math.min(top, height - MARGIN - tall))}px`
  popup.scrollTop = scrolled
}
