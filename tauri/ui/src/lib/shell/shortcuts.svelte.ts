/** Keys to actions (architecture/ui.md §10). The keys come from Rust, with the user's changes in Keybinds.json. */
import { callApp, onEvent, onMissedEvents } from '$lib/api'
import { finishEdits, isDialogOpen, isTextEntry } from '$lib/kit'
import type { BindingInfo, KeybindId } from '../../bindings/sb-settings/settings'
import { shortcuts, type Shortcut } from './define'
import { report } from './report'
import { activeContext, shell } from './state.svelte'

let bindings = $state.raw<Partial<Record<KeybindId, BindingInfo[]>>>({})

export async function loadKeybinds() {
  const { keys } = await callApp('settings/keybinds')
  bindings = Object.fromEntries(keys.map(({ id, bindings }) => [id, bindings]))
}

/** The first key of an action, for menus and tooltips: `Ctrl+D`. Undefined when it has none. */
export function keyText(id: KeybindId): string | undefined {
  return bindings[id]?.find(({ code, text }) => code !== null && text)?.text
}

const mac = navigator.platform.startsWith('Mac')
type Chord = Pick<KeyboardEvent, 'code' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'>
const ctrl = (event: Pick<Chord, 'ctrlKey' | 'metaKey'>) => event.ctrlKey || (mac && event.metaKey)

/** As in the C#: a key that the action doesn't ask for doesn't stop it. */
function matches(binding: BindingInfo, event: Chord): boolean {
  return (
    binding.code !== null &&
    binding.code === event.code &&
    (!binding.ctrl || ctrl(event)) &&
    (!binding.shift || event.shiftKey) &&
    (!binding.alt || event.altKey)
  )
}

/** For an input owner which needs to consume a key before it reaches editor shortcuts. */
export function boundTo(id: KeybindId, event: Chord): boolean {
  return bindings[id]?.some((binding) => matches(binding, event)) ?? false
}

/** Where the keyboard was last, as a program's window keeps the focus while its menu is used. */
let last: Element | undefined

/** `param/rows`, or what is inside a panel and has a name of its own. */
function place(): string {
  const { dock } = shell
  if (!dock) return shell.editor
  const box = document.querySelector('[data-editor-shown]')
  const focused = document.activeElement
  const at = focused && box?.contains(focused) ? focused : last && box?.contains(last) ? last : undefined
  return at?.closest('[data-focus]')?.getAttribute('data-focus') ?? dock.panel ?? shell.editor
}

function fits({ context }: Shortcut, place: string): number {
  if (context === undefined) return 0
  let best = -1
  for (const one of typeof context === 'string' ? [context] : context) {
    if (place === one || place.startsWith(`${one}/`)) best = Math.max(best, one.length)
  }
  return best
}

const weight = ({ ctrl, shift, alt }: BindingInfo) => Number(ctrl) + Number(shift) + Number(alt)

/** Those that may act now, the one that is meant most first. */
function find(event: KeyboardEvent, typing: boolean): Shortcut[] {
  const here = place()
  const found: { shortcut: Shortcut; keys: number; near: number; age: number }[] = []
  let age = 0
  for (const shortcut of shortcuts.values()) {
    age++
    if (typing && !shortcut.whileTyping) continue
    if (event.repeat && !(typeof shortcut.repeat === 'function' ? shortcut.repeat() : shortcut.repeat)) continue
    if (shortcut.owner && !shortcut.owner.current) continue
    const near = fits(shortcut, here)
    if (near < 0) continue
    const keys = bindings[shortcut.id]?.filter((binding) => matches(binding, event)) ?? []
    if (keys.length) found.push({ shortcut, near, age, keys: Math.max(...keys.map(weight)) })
  }
  // Ctrl+Alt+Z is also Ctrl+Z with a key too many
  found.sort((a, b) => b.keys - a.keys || b.near - a.near || b.age - a.age)
  return found.map(({ shortcut }) => shortcut)
}

function run(shortcut: Shortcut): boolean {
  // A project need not be there for what acts everywhere
  const context = activeContext() ?? {
    api: undefined,
    editor: shell.editor,
    view: 0,
    history: { editor: shell.editor, view: 0 },
  }
  try {
    const result = shortcut.run(context)
    if (result === false) return false
    if (result instanceof Promise) result.catch(report)
  } catch (error) {
    report(error)
  }
  return true
}

function press(event: KeyboardEvent) {
  const target = event.composedPath()[0]
  const typing = isTextEntry(target as Element)
  // The end of a composition is no key either. WebKit sends it with this code
  const composing = event.isComposing || event.keyCode === 229
  const inPopup = target instanceof Element && target.closest('.kit-popup') !== null
  if (!composing && !event.defaultPrevented && !isDialogOpen() && (!inPopup || typing)) {
    for (const shortcut of find(event, typing)) {
      // What is typed is applied first, so that it is part of what is saved
      if (typing) finishEdits()
      if (!run(shortcut)) continue
      event.preventDefault()
      return
    }
  }
  if (ofTheBrowser(event, typing)) event.preventDefault()
}

const CTRL_KEYS = new Set(
  ['F', 'G', 'H', 'J', 'N', 'O', 'P', 'R', 'S', 'T', 'U', 'W', 'D', 'E', 'K', 'L'].map((key) => `Key${key}`),
)
const ZOOM_KEYS = new Set(['Equal', 'Minus', 'Digit0', 'NumpadAdd', 'NumpadSubtract', 'Numpad0'])
const BARE_KEYS = new Set(['F1', 'F3', 'F5', 'F6', 'F7', 'F10', 'F11'])

/** What the webview does by itself: load the page again, find, print, zoom, go back. */
function ofTheBrowser(event: KeyboardEvent, typing: boolean): boolean {
  if (ctrl(event) && !event.altKey) {
    // Leave Command+H to the native Hide menu item. Control+H is still browser history.
    if (mac && event.metaKey && !event.ctrlKey && !event.shiftKey && event.code === 'KeyH') return false
    if (import.meta.env.DEV && event.code === 'KeyR') return false
    if (CTRL_KEYS.has(event.code) || ZOOM_KEYS.has(event.code)) return true
    // The whole page would be selected
    if (event.code === 'KeyA') return !typing
  }
  if (event.altKey && !ctrl(event) && (event.code === 'ArrowLeft' || event.code === 'ArrowRight'))
    return !mac || !typing
  return BARE_KEYS.has(event.code) || event.key === 'BrowserBack' || event.key === 'BrowserForward'
}

export async function startShortcuts(): Promise<() => void> {
  const controller = new AbortController()
  const { signal } = controller
  // In the page's last step, so that a list or a menu that uses the key has it first
  addEventListener('keydown', press, { signal })
  document.addEventListener(
    'focusin',
    (event) => {
      const target = event.target as Element
      if (target.closest('[data-focus]')) last = target
    },
    { signal },
  )
  addEventListener('wheel', (event) => ctrl(event) && event.preventDefault(), { signal, passive: false })
  // Middle and side buttons
  addEventListener('auxclick', (event) => event.button >= 3 && event.preventDefault(), { signal })
  addEventListener('mouseup', (event) => event.button >= 3 && event.preventDefault(), { signal })
  addEventListener(
    'contextmenu',
    (event) => {
      if (!isTextEntry(event.target as Element) && !(event.target as Element).closest('.kit-selectable')) {
        event.preventDefault()
      }
    },
    { signal },
  )
  const load = () => void loadKeybinds().catch(report)
  // The language is part of what a key is called
  const stops = [onEvent('settings-changed', load), onEvent('locale-changed', load), onMissedEvents(load)]
  await loadKeybinds().catch(report)
  return () => {
    controller.abort()
    stops.forEach((stop) => stop())
  }
}
