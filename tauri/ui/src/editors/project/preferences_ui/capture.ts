import type { SetBinding } from '../../../bindings/ed-project/preferences_ui'

export type Pressed = Pick<SetBinding, 'pressed' | 'ctrl' | 'shift' | 'alt'>

const mac = navigator.platform.startsWith('Mac')
const modifiers = new Set(['Control', 'Shift', 'Alt', 'AltGraph', 'Meta', 'OS'])

/** What the user holds. On a Mac Command counts as Ctrl, as it does when a shortcut is pressed. */
const held = (event: KeyboardEvent | PointerEvent) => ({
  ctrl: event.ctrlKey || (mac && event.metaKey),
  shift: event.shiftKey,
  alt: event.altKey,
})

/**
 * Waits for a key with its modifiers, or for a mouse button. Nothing else on the page gets it, not even the shortcuts. Returns
 * what ends the waiting. A click elsewhere than on `button` while waiting for a key, Escape while waiting for the mouse, and
 * leaving the window give it up.
 */
export function capture(
  what: 'Keyboard' | 'Mouse',
  button: Element,
  pressed: (what: Pressed) => void,
  cancelled: () => void,
) {
  const controller = new AbortController()
  const options = { capture: true, signal: controller.signal }
  const take = (event: Event) => {
    event.preventDefault()
    event.stopPropagation()
  }
  /** The rest of the same press: the key repeats and goes up, which would click the button that has the focus. */
  const takeKey = (code: string) => {
    const rest = new AbortController()
    const options = { capture: true, signal: rest.signal }
    addEventListener(
      'keydown',
      (event) => {
        if (event.code !== code) return
        if (event.repeat) take(event)
        else rest.abort()
      },
      options,
    )
    addEventListener(
      'keyup',
      (event) => {
        if (event.code !== code) return
        take(event)
        rest.abort()
      },
      options,
    )
    addEventListener('blur', (event) => event.target === window && rest.abort(), options)
  }
  /**
   * The rest of the same click: the button goes up, and may open a menu, after the waiting has ended. The buttons for back and
   * forward do that when they go up.
   */
  const takeClick = () => {
    const rest = new AbortController()
    for (const name of ['mousedown', 'mouseup', 'click', 'auxclick', 'contextmenu']) {
      addEventListener(name, take, { capture: true, signal: rest.signal })
    }
    addEventListener('pointerup', () => setTimeout(() => rest.abort()), { capture: true, once: true })
  }

  addEventListener(
    'keydown',
    (event) => {
      take(event)
      if (event.repeat || modifiers.has(event.key)) return
      if (what === 'Mouse' && event.code !== 'Escape') return
      controller.abort()
      takeKey(event.code)
      if (what === 'Mouse') cancelled()
      else pressed({ pressed: { kind: 'Key', code: event.code }, ...held(event) })
    },
    options,
  )
  addEventListener(
    'pointerdown',
    (event) => {
      // Its click ends the waiting
      if (what === 'Keyboard' && button.contains(event.target as Node)) return
      controller.abort()
      if (what === 'Keyboard') return cancelled()
      // Without its default there would be no other events of the mouse, and nothing to stop the page from going back
      event.stopPropagation()
      takeClick()
      pressed({ pressed: { kind: 'Button', button: event.button }, ...held(event) })
    },
    options,
  )
  addEventListener(
    'blur',
    (event) => {
      if (event.target !== window) return
      controller.abort()
      cancelled()
    },
    options,
  )
  return () => controller.abort()
}
