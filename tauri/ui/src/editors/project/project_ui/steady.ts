const DISTANCE = 6

/**
 * Pressing a button applies the text field that was left, which can move the button away from under the pointer before it is
 * released. The browser then sees no click. So the pressed one keeps the pointer, until the user really moves it.
 */
export function steadyClicks(area: HTMLElement) {
  let pressed: { target: Element; id: number; x: number; y: number } | undefined
  const release = () => {
    if (pressed?.target.hasPointerCapture(pressed.id)) pressed.target.releasePointerCapture(pressed.id)
    pressed = undefined
  }
  const down = (event: PointerEvent) => {
    const target = (event.target as Element).closest('button, label')
    if (event.button !== 0 || !target) return
    target.setPointerCapture(event.pointerId)
    pressed = { target, id: event.pointerId, x: event.clientX, y: event.clientY }
  }
  const move = ({ clientX, clientY }: PointerEvent) => {
    if (pressed && Math.hypot(clientX - pressed.x, clientY - pressed.y) > DISTANCE) release()
  }
  const end = () => (pressed = undefined)
  // Before the field is left
  area.addEventListener('pointerdown', down, true)
  area.addEventListener('pointermove', move)
  area.addEventListener('pointerup', end)
  area.addEventListener('pointercancel', end)
  return () => {
    area.removeEventListener('pointerdown', down, true)
    area.removeEventListener('pointermove', move)
    area.removeEventListener('pointerup', end)
    area.removeEventListener('pointercancel', end)
  }
}
