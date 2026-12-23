/** Where the user has put things. Rust keeps it in `tauri-layout.json`, which the C# program doesn't know. */
import { callApp } from '$lib/api'
import { report } from './report'

export interface EditorLayout {
  /** As dockview writes it. */
  grid?: unknown
  slots?: number[]
  /** The panels there were, so that a new one is shown and one that the user closed isn't. */
  known?: string[]
}

interface Layout {
  version: 1
  /** By the id of the editor. The projects share it, as in the C# program. */
  editors: Record<string, EditorLayout>
  /** The share of the window that the log takes. */
  log?: number
}

let layout: Layout = { version: 1, editors: {} }
let timer: ReturnType<typeof setTimeout> | undefined
/** What is there but can't be read isn't written over. */
let usable = false

/** Before the first editor is shown. */
export async function loadLayout() {
  clearTimeout(timer)
  timer = undefined
  layout = { version: 1, editors: {} }
  usable = false
  const text = await callApp('page/layout')
  usable = true
  if (!text) return
  try {
    const read = JSON.parse(text) as Partial<Layout> | null
    if (read?.version === 1 && read.editors && typeof read.editors === 'object') layout = read as Layout
  } catch (error) {
    // Only an arrangement of panels is lost
    console.warn('tauri-layout.json is damaged', error)
  }
}

export const layoutOf = (editor: string): EditorLayout | undefined =>
  Object.hasOwn(layout.editors, editor) ? layout.editors[editor] : undefined

export function saveLayout(editor: string, value: EditorLayout) {
  layout.editors[editor] = value
  later()
}

export const logShare = () => (typeof layout.log === 'number' ? layout.log : 0.3)

export function saveLogShare(share: number) {
  layout.log = share
  later()
}

function later() {
  clearTimeout(timer)
  timer = setTimeout(flushLayout, 500)
}

/** Now, as the page may be about to end. */
export function flushLayout() {
  if (timer === undefined) return
  clearTimeout(timer)
  timer = undefined
  if (usable) callApp('page/save-layout', JSON.stringify(layout)).catch(report)
}
