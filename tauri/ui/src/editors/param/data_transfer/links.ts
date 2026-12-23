import type { TransferActions } from './menus'
import type { RowKind } from './state.svelte'

/** In the order of `ParamUpgradeRowGetType`. */
const rowKinds: RowKind[] = ['All', 'Modified', 'Selected']

/** From its name in C# or its number, which C# itself uses too. */
const kindOf = (rows: string | undefined) =>
  rowKinds.find((kind, number) => rows === `${kind}Rows` || rows === String(number))

/**
 * Opens the window that a command such as `param/menu/massEditSingleCSVExport/Name/SelectedRows` is for. None when it is
 * for other rows than these, as in C#.
 */
export function followLink(command: string, act: Pick<TransferActions, 'show' | 'import'>) {
  const [editor, menu, name, ...rest] = command.split('/')
  if (editor !== 'param' || menu !== 'menu') return
  if (name === 'massEditCSVImport') act.import()
  else if (name === 'massEditSingleCSVImport') act.import(rest[0])
  else if (name === 'massEditCSVExport') {
    const rows = kindOf(rest[0])
    if (rows) act.show(rows)
  } else if (name === 'massEditSingleCSVExport') {
    const rows = kindOf(rest[1])
    if (rows) act.show(rows, rest[0])
  }
}
