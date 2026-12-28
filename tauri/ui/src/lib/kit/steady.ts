/**
 * Pressing something applies the text field that was left, and what that shows or hides can move the pressed button away from
 * under the pointer before it is released. The browser then sees no click. So the button keeps the pointer until it is
 * released, or until the user really moves it. The kit does this for the whole page.
 */
import { isTextEntry } from './focus'

const DISTANCE = 6
/** What acts on a click. A list selects when it is pressed already. */
const CLICKED = 'button, a, summary, label, input[type="checkbox"], input[type="radio"], [role="tab"]'

let pressed: { target: Element; id: number; x: number; y: number; moved: boolean } | undefined

function down(event: PointerEvent) {
  pressed = undefined
  const at = event.target
  if (event.button !== 0 || !event.isPrimary || !(at instanceof Element)) return
  const target = at.closest(CLICKED)
  // Text is selected and a slider moved with the pointer, also inside a label
  if (!target || isTextEntry(at) || at.closest('input[type="range"], select')) return
  try {
    target.setPointerCapture(event.pointerId)
  } catch {
    // An event that a test has made up has no pointer
    return
  }
  pressed = { target, id: event.pointerId, x: event.clientX, y: event.clientY, moved: false }
}

function move({ pointerId, clientX, clientY }: PointerEvent) {
  if (pressed?.id !== pointerId || pressed.moved || Math.hypot(clientX - pressed.x, clientY - pressed.y) <= DISTANCE)
    return
  pressed.moved = true
  if (pressed.target.hasPointerCapture(pointerId)) pressed.target.releasePointerCapture(pointerId)
}

const end = () => (pressed = undefined)

function up(event: PointerEvent) {
  const press = pressed
  if (press?.id !== event.pointerId) return
  end()
  if (!press.moved || !(event.target instanceof Node) || press.target.contains(event.target)) return
  // WebKit can send the click to the old capture owner even when the
  // release went elsewhere. Ignore only that press, never a keyboard click.
  const cancel = (click: MouseEvent) => {
    if (!click.detail || !(click.target instanceof Node) || !press.target.contains(click.target)) return
    if ('pointerId' in click && click.pointerId !== press.id) return
    click.preventDefault()
    click.stopImmediatePropagation()
  }
  document.addEventListener('click', cancel, true)
  setTimeout(() => document.removeEventListener('click', cancel, true), 0)
}

/** The press has become a drag, which has the pointer now. */
export const endPress = end

// In the capture phase: before the field is left, and also when something keeps the event for itself
document.addEventListener('pointerdown', down, true)
document.addEventListener('pointermove', move, true)
document.addEventListener('pointerup', up, true)
document.addEventListener('pointercancel', end, true)
