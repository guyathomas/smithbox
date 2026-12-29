/**
 * The components every editor uses (tauri/docs/wave-1.md, core-ui-kit). `gallery.html` shows them all. The page calls
 * `startKit()` once before it shows anything.
 */
import './default-theme.css'
import './kit.css'
import './steady'

export { default as Alias } from './Alias.svelte'
export { default as Button } from './Button.svelte'
export { default as Checkbox } from './Checkbox.svelte'
export { default as ColorField } from './ColorField.svelte'
export { default as Combo } from './Combo.svelte'
export { default as Confirm } from './Confirm.svelte'
export { default as ContextMenu } from './ContextMenu.svelte'
export { default as Dialog } from './Dialog.svelte'
export { default as EmptyState } from './EmptyState.svelte'
export { default as ErrorPanel } from './ErrorPanel.svelte'
export { default as HelpButton } from './HelpButton.svelte'
export { default as Icon } from './Icon.svelte'
export { default as IconButton } from './IconButton.svelte'
export { default as Menu } from './Menu.svelte'
export { default as MenuBar } from './MenuBar.svelte'
export { default as MenuList } from './MenuList.svelte'
export { default as NumberField } from './NumberField.svelte'
export { default as Popup } from './Popup.svelte'
export { default as Progress } from './Progress.svelte'
export { default as RangeField } from './RangeField.svelte'
export { default as Rows } from './Rows.svelte'
export { default as SearchField } from './SearchField.svelte'
export { default as Section } from './Section.svelte'
export { default as Select } from './Select.svelte'
export { default as Splitter } from './Splitter.svelte'
export { default as Table, type TableColumn, type TableSort } from './Table.svelte'
export { default as Tabs, type Tab } from './Tabs.svelte'
export { default as TextArea } from './TextArea.svelte'
export { default as TextField } from './TextField.svelte'
export { default as Toolbar } from './Toolbar.svelte'
export { default as Tooltip } from './Tooltip.svelte'
export { default as Tree } from './Tree.svelte'
export { default as VanillaMark } from './VanillaMark.svelte'
export { default as VirtualList, type DropWhere } from './VirtualList.svelte'

export {
  aliasMode,
  hasText,
  look,
  setLook,
  setTexts,
  setTheme,
  startKit,
  t,
  type Colors,
  type Look,
} from './backend.svelte'
export { fromHsv, toHsv, type Color } from './color'
export { choose, confirm, type Choices, type Question } from './confirm'
export { drag, drop, type DragData, type DragMove, type DragOptions, type DropOptions, type DropPlace } from './drag'
export { finishEdits, joinEdits } from './edit.svelte'
export { isDialogOpen, isTextEntry } from './focus'
export { icons, type IconName } from './icons'
export { onEnter } from './keys'
export { latest } from './latest'
export { afterSelecting, type Outdated } from './list.svelte'
export type { MenuAction, MenuItem } from './menu'
export { pointAnchor, type Anchor, type Side } from './place'
export { fit, parse, type Range } from './range'
export { tooltip, type TooltipOptions } from './tooltip'
export type { Tone } from './types'
