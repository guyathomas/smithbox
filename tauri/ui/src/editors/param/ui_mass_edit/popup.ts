import { mount, unmount } from 'svelte'
import { projectApi, type EventOf, type ProjectApi } from '$lib/api'
import { finishEdits } from '$lib/kit'
import CommandPopup from './CommandPopup.svelte'
import { pageOf } from './state.svelte'

let shown: ReturnType<typeof mount> | undefined

function close() {
  const old = shown
  shown = undefined
  // After it gave the focus back
  if (old) setTimeout(() => void unmount(old))
}

interface Begin {
  /** Undefined: what was written last. */
  text?: string
  /** Opens the autofill menu for a command that begins so, or for a whole one. */
  autofill?: string
}

/** Opens the command palette over the window. */
export function openPopup(api: ProjectApi, view: number, { text, autofill }: Begin = {}) {
  // What is being typed in the panel would take the place of the new text
  finishEdits()
  if (text !== undefined) pageOf(api.id, view).input = text
  close()
  shown = mount(CommandPopup, { target: document.body, props: { api, view, autofill, onclose: close } })
}

const LINK = 'param/menu/massEditRegex'

/** Follows `param/menu/massEditRegex[/<text>]`, which is for the active view. */
export async function follow({ project, command }: EventOf<'navigate'>) {
  const api = projectApi(project)
  const views = await api.call('param/views')
  const text = command.slice(LINK.length + 1)
  openPopup(api, views.find(({ active }) => active)?.view ?? 0, { text: text || undefined })
}

/** Runs what is written for the view. The popup shows how it went, as no panel may be open. */
export async function applyInput(api: ProjectApi, view: number) {
  const page = pageOf(api.id, view)
  if (page.input.trim()) await page.run(api, view, 'apply')
  openPopup(api, view)
}

/** What the menu of a row leads to. The commands are for the rows that are selected when they run. */
export function massEditRows(api: ProjectApi, view: number, how: 'Palette' | 'Autofill') {
  openPopup(api, view, how === 'Autofill' ? { autofill: '' } : { text: 'selection: ' })
}

/** What the menu of a field leads to. `Add` writes the field to what is already there, for the palette's panel. */
export function massEditField(api: ProjectApi, view: number, how: 'Add' | 'Palette' | 'Autofill', field: string) {
  // It is a pattern there, and a space ends it
  const name = field.replace(/[\\*+?|{[()^$.#:;]/g, '\\$&').replaceAll(' ', '\\s')
  const command = `selection: ${name}: `
  if (how === 'Add') {
    const page = pageOf(api.id, view)
    page.input = page.input ? page.input + name : command
  } else openPopup(api, view, how === 'Autofill' ? { autofill: command } : { text: command })
}
