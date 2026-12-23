import type { TransferActions } from './menus'
import type { RowKind } from './state.svelte'

const rowKinds: Record<string, RowKind> = { AllRows: 'All', ModifiedRows: 'Modified', SelectedRows: 'Selected' }

/** Opens the window that a command such as `param/menu/massEditSingleCSVExport/Name/SelectedRows` is for. */
export function followLink(command: string, act: Pick<TransferActions, 'show' | 'import'>) {
  const [editor, menu, name, ...rest] = command.split('/')
  if (editor !== 'param' || menu !== 'menu') return
  if (name === 'massEditCSVImport') act.import()
  else if (name === 'massEditSingleCSVImport') act.import(rest[0])
  else if (name === 'massEditCSVExport') act.show(rowKinds[rest[0] ?? ''] ?? 'All')
  else if (name === 'massEditSingleCSVExport') act.show(rowKinds[rest[1] ?? ''] ?? 'All', rest[0])
}
