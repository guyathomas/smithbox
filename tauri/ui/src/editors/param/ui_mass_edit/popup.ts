import { mount, unmount } from 'svelte'
import { projectApi, type EventOf, type ProjectApi } from '$lib/api'
import CommandPopup from './CommandPopup.svelte'
import { pageOf } from './state.svelte'

let shown: ReturnType<typeof mount> | undefined

function close() {
  const old = shown
  shown = undefined
  // After it gave the focus back
  if (old) setTimeout(() => void unmount(old))
}

/** Opens the command palette over the window, with a text to begin with or what was written last. */
export function openPopup(api: ProjectApi, view: number, text?: string) {
  if (text !== undefined) pageOf(api.id, view).input = text
  close()
  shown = mount(CommandPopup, { target: document.body, props: { api, view, onclose: close } })
}

const LINK = 'param/menu/massEditRegex'

/** Follows `param/menu/massEditRegex[/<text>]`, which is for the active view. */
export async function follow({ project, command }: EventOf<'navigate'>) {
  const api = projectApi(project)
  const views = await api.call('param/views')
  const text = command.slice(LINK.length + 1)
  openPopup(api, views.find(({ active }) => active)?.view ?? 0, text || undefined)
}

/** Runs what is written for the view. The popup shows how it went, as no panel may be open. */
export async function applyInput(api: ProjectApi, view: number) {
  const page = pageOf(api.id, view)
  if (page.input.trim()) await page.run(api, view, 'apply')
  openPopup(api, view)
}
