import type { MenuItem } from '$lib/kit'
import { activeContext } from '$lib/shell'
import { clearNames, generateNames, openNameEdit, type NameEdit } from './actions'
import { live } from './live.svelte'
import { nameItems } from './menus'

/** `Name Manipulation` in the menu of a row, for the rows that are selected when an entry is chosen. */
export function nameMenu(): MenuItem {
  const at = () => {
    const context = activeContext()
    return context?.api && { api: context.api, view: context.view }
  }
  const clear = () => {
    const target = at()
    if (target) clearNames(target)
  }
  const edit = (edit: NameEdit) => {
    const target = at()
    if (target) openNameEdit(target, edit)
  }
  const generate = () => {
    const target = at()
    if (target) generateNames(target, 'SelectedRows')
  }
  return nameItems(live()?.names, clear, edit, generate)
}
