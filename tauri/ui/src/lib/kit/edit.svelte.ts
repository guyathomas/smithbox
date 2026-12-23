/** The rules for text fields (architecture/ui.md §10): when an edit is applied, and to what. */
import { onDestroy } from 'svelte'
import { ApiError } from '$lib/api'
import { leaveField } from './focus'

export interface FieldOptions<T> {
  value: () => string
  target: () => T
  commit: (text: string, target: T) => unknown
  multiline?: boolean
}

export interface Field {
  /** Applies what was typed, if anything was; the focus stays. */
  finish(): void
  /** Gives up what is being typed. */
  cancel(): void
}

/** The field with an edit that isn't applied yet. */
let active: Field | undefined
/** What isn't a field of the kit but also keeps text back until it is left, such as the code editor. */
const others = new Set<Field>()

/** Puts an editor that isn't a field of the kit under the same rules. Returns what takes it out again. */
export function joinEdits(field: Field): () => void {
  others.add(field)
  return () => others.delete(field)
}

/** Applies what is being typed; the field keeps the focus. For saving by a shortcut, and before a panel closes. */
export function finishEdits() {
  active?.finish()
  for (const field of [...others]) field.finish()
}

// In the capture phase, so before the click takes the focus. relatedTarget is no use: WebKit doesn't focus buttons
document.addEventListener(
  'pointerdown',
  (event) => {
    if (event.button !== 0) return
    if (!(event.target as Element | null)?.closest?.('[data-cancel]:not([aria-disabled])')) return
    active?.cancel()
    for (const field of [...others]) field.cancel()
  },
  true,
)

/** How long a field shows the text it sent while the new value is on its way. */
const SETTLE = 300

/** The state behind a text field. Call it while the component is made. */
export function fieldEdit<T>(options: FieldOptions<T>) {
  /** Undefined: the field follows its value. */
  let edit = $state.raw<{ text: string; start: string; target: T }>()
  // The same for the logic: while a component is taken down, state reads as it was before
  let pending: typeof edit
  /** The last edit that was sent, until its value arrives or it is refused. */
  let sent = $state.raw<{ text: string; base: string; target: T; error?: string }>()
  let gone = false

  const waiting = $derived(
    sent && sent.base === options.value() && same(sent.target, options.target()) ? sent : undefined,
  )
  const text = $derived(edit?.text ?? waiting?.text ?? options.value())

  const field: Field = {
    finish() {
      const done = pending
      forget()
      if (!done || done.text === done.start) return
      // A refused text that is put back needs no edit
      if (waiting?.error !== undefined && done.text === options.value() && same(done.target, options.target())) {
        sent = undefined
        return
      }
      apply(done.text, done.target)
    },
    cancel() {
      forget()
      if (sent?.error !== undefined) sent = undefined
    },
  }

  function forget() {
    edit = pending = undefined
    if (active === field) active = undefined
  }

  function apply(text: string, target: T) {
    const base = options.value()
    sent = undefined
    const result = options.commit(text, target)
    // Nobody is left to show a failure, so it goes to the window's unhandledrejection
    if (gone || !(result instanceof Promise)) return
    const mine = { text, base, target }
    sent = mine
    result.then(
      () => setTimeout(() => sent === mine && (sent = undefined), SETTLE),
      (error: unknown) => {
        if (gone || sent !== mine || !waiting) throw error
        sent = { ...mine, error: ApiError.from(error).message }
      },
    )
  }

  onDestroy(() => {
    gone = true
    // WebKit sends no blur when a field is removed
    field.finish()
  })

  return {
    get text() {
      return text
    },
    /** Why the last edit was refused. The field keeps its text, so that it can be corrected. */
    get error() {
      return edit ? undefined : waiting?.error
    },
    get editing() {
      return edit !== undefined
    },
    oninput(event: Event & { currentTarget: HTMLInputElement | HTMLTextAreaElement }) {
      const now = event.currentTarget.value
      // A copy: the page may change the object it handed over
      edit = pending = pending
        ? { ...pending, text: now }
        : { text: now, start: text, target: $state.snapshot(options.target()) as T }
      active = field
    },
    onblur: () => field.finish(),
    onkeydown(event: KeyboardEvent & { currentTarget: HTMLElement }) {
      // Enter and Escape that end an IME composition. WebKit sends them after it, with this code
      if (event.isComposing || event.keyCode === 229) return
      if (event.key === 'Escape') {
        if (edit || waiting?.error !== undefined) {
          // Only the text is given up, not the dialog around it
          event.preventDefault()
          event.stopPropagation()
          field.cancel()
        }
        leaveField(event.currentTarget)
      } else if (event.key === 'Enter' && (!options.multiline || event.ctrlKey || event.metaKey)) {
        event.preventDefault()
        event.stopPropagation()
        leaveField(event.currentTarget)
      }
    },
  }
}

/** Targets are ids or small objects of ids, which a component often makes anew. */
function same(a: unknown, b: unknown): boolean {
  return a === b || JSON.stringify(a) === JSON.stringify(b)
}
