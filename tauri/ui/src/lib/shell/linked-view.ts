import type { ProjectId } from '../../bindings/contract'
import { openPanel, shell } from '$lib/shell'
import { editorOfPanel } from './define'

/** A link has resolved, possibly after a file read. Don't change projects or bring a previous editor back. */
export function showLinkedView(project: ProjectId, view: number, focus: string, others: string[]) {
  if (shell.selected !== project || shell.editor !== editorOfPanel(focus)) return false
  const dock = shell.dock
  if (dock?.ready && !dock.views.some((owner) => owner.view === view)) return false
  for (const panel of others) openPanel(panel, { view, focus: false })
  openPanel(focus, { view })
  return true
}
