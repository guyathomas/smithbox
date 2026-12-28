import { onDestroy } from 'svelte'
import type { ProjectId } from '../../bindings/contract'
import { onEvent } from '$lib/api'
import { openPanel, shell } from '$lib/shell'
import { editorOfPanel } from './define'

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
  let round = 0
  const stop = onEvent('view-changed', (event) => {
    if (event.project !== project || event.editor !== editor) return
    if (event.change === 'Selection' || event.change === 'Closed') round++
  })
  onDestroy(() => {
    round++
    stop()
  })
  const here = () => shell.selected === project && shell.editor === editor
  return async (request: number, prepare: (view: number) => Promise<boolean>) => {
    if (request <= progress.lastJump) return false
    progress.lastJump = request
    if (!here()) return false
    const view = owner()
    const dock = shell.dock
    const before = dock?.view
    const mine = ++round
    if (!(await prepare(view))) return false
    if (mine !== round || progress.lastJump !== request || view !== owner() || !here()) return false
    if (shell.dock !== dock || dock?.view !== before) return false
    if (dock?.ready && !dock.views.some((tab) => tab.view === view)) return false
    for (const panel of others) openPanel(panel, { view, focus: false })
    openPanel(focus, { view })
    return true
  }
}
