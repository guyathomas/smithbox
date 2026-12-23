/** How far the box of each tab is scrolled. */
export type Places = Record<string, number>

/** A tab is made anew when it is selected. This brings it back to where it was. */
export const keepScroll = (places: Places, tab: string) => (box: Element) => {
  box.scrollTop = places[tab] ?? 0
  const keep = () => (places[tab] = box.scrollTop)
  box.addEventListener('scroll', keep, { passive: true })
  return () => box.removeEventListener('scroll', keep)
}
