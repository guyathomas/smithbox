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
