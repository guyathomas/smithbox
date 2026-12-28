import type { Snippet } from 'svelte'
import type { IconName } from './icons'

export interface MenuAction {
  label: string
  icon?: IconName
  /** As the user reads it: `Ctrl+D`. The key itself is the shell's. */
  shortcut?: string
  tip?: string
  /** A text says why. */
  disabled?: boolean | string
  /** Makes it a switch, and the menu stays open. */
  checked?: boolean
  /** For what destroys something. */
  danger?: boolean
  onselect?: () => void
  /** A menu inside the menu. */
  items?: MenuItem[]
}

/** Fields between the entries. Tab goes into them and, after the last one, out of the menu. */
export interface MenuFields {
  fields: Snippet
}

export type MenuItem = MenuAction | MenuFields | { heading: string } | '-'

export const isAction = (item: MenuItem): item is MenuAction => item !== '-' && 'label' in item

/** A Mac browser may send Shift+F10 without a contextmenu event. Target the
 * focused element and leave native handling alone if no menu answers. */
export function menuKey(event: KeyboardEvent) {
  if (event.key !== 'F10' || !event.shiftKey || !(event.target instanceof Element)) return
  if (event.defaultPrevented || event.isComposing || event.ctrlKey || event.metaKey || event.altKey) return
  const menu = new MouseEvent('contextmenu', { bubbles: true, cancelable: true })
  if (!event.target.dispatchEvent(menu)) {
    event.preventDefault()
    event.stopPropagation()
  }
}
