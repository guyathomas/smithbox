/** The preferences of the script editors, read once for all that are on the page. */
import { callApp, onEvent, onMissedEvents } from '$lib/api'

/** By their names in the C# program, with its defaults. */
const state = $state({
  Interface_CodeEditor_TabSize: 4,
  Interface_CodeEditor_InsertSpaces: false,
  Interface_CodeEditor_ShowWhitespace: false,
  Interface_CodeEditor_AutoComplete: true,
  Interface_CodeEditor_HoverDocs: true,
})
export const settings: Readonly<typeof state> = state

async function load() {
  try {
    Object.assign(state, await callApp('settings/get', { keys: Object.keys(state) as (keyof typeof state)[] }))
  } catch {
    // The last ones stay. The kit asks for its own the same way, and tells when that fails
  }
}

let users = 0
let stop = () => {}

/** Keeps them up to date until the returned function is called. */
export function followSettings(): () => void {
  if (users++ === 0) {
    const stops = [onEvent('settings-changed', () => void load()), onMissedEvents(() => void load())]
    stop = () => stops.forEach((stop) => stop())
    void load()
  }
  return () => {
    if (--users === 0) stop()
  }
}
