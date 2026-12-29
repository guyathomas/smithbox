import { onDestroy, untrack } from 'svelte'
import type { ProjectId } from '../../bindings/contract'
import { onEvent } from '$lib/api'
import { openPanel, shell } from '$lib/shell'
import { editorOfPanel } from './define'

type Prepare = (view: number) => Promise<boolean>

/** Follow an explicit navigation request once. A view can own the linked file behind another set of tabs.
 * The editor checks its target, opening any folded ancestors. A newer selection wins during that call. */
export function linkedView(
  project: ProjectId,
  owner: () => number,
  focus: string,
  others: string[],
  progress = { lastJump: 0 },
) {
  const editor = editorOfPanel(focus)
  function begin(request: number, prepare: Prepare) {
    const view = owner()
    const dock = shell.dock
    return { request, view, dock, before: dock?.view, ready: prepare(view), awaitingSelection: false }
  }
  let pending: ReturnType<typeof begin> | undefined
  const stop = onEvent('view-changed', (event) => {
    if (!pending || event.project !== project || event.editor !== editor) return
    // Active and Selection can describe the same link. Wait for the refreshed selection
    // to confirm its request before focusing, without repeating an edit that unfolds rows.
    if (event.change === 'Selection' && event.view === pending.view) pending.awaitingSelection = true
    else if (event.change === 'Selection' || event.change === 'Closed') pending = undefined
  })
  onDestroy(() => {
    pending = undefined
    stop()
  })
  const here = () => shell.selected === project && shell.editor === editor
  async function show(request: number, prepare: Prepare) {
    if (request > progress.lastJump) {
      progress.lastJump = request
      pending = begin(request, prepare)
    } else if (request !== pending?.request || !pending.awaitingSelection) return false
    const mine = pending
    mine.awaitingSelection = false
    const valid = await mine.ready
    if (pending !== mine || mine.awaitingSelection) return false
    pending = undefined
    const { view, dock, before } = mine
    if (!valid || progress.lastJump !== request || view !== owner() || !here()) return false
    if (shell.dock !== dock || dock?.view !== before) return false
    if (dock?.ready && !dock.views.some((tab) => tab.view === view)) return false
    for (const panel of others) openPanel(panel, { view, focus: false })
    openPanel(focus, { view })
    return true
  }
  // Selection can arrive before Navigate activates this project and editor. Track visibility
  // in the panel's effect, leaving the request untouched until it can be shown.
  return (request: number, prepare: Prepare) => {
    if (!here()) {
      pending = undefined
      return Promise.resolve(false)
    }
    return untrack(() => show(request, prepare))
  }
}
