/** The right-click menu (CodeEditorWidget.cs). What can never be used in this text is left out. */
import { redoDepth, undoDepth } from '@codemirror/commands'
import { platform } from '$lib/api'
import { t, type MenuItem } from '$lib/kit'
import { goToBracket, matchingPlace } from './brackets'
import type { Core } from './core.svelte'
import { toggleComment } from './edits'
import { closed, foldAll, foldAt, foldRanges, unfoldAll, unfoldAt } from './folds'
import { selectAll } from './moves'
import { languageOf } from './tokens'
import { redo, undo } from './undo'

interface Where {
  /** The entries of the one who uses the editor. */
  hosts: MenuItem[]
  /** The line that was pressed, from 0. */
  line: number
  folds: boolean
}

export function menuItems(core: Core, { hosts, line, folds }: Where): MenuItem[] {
  const { view, finder } = core
  const { state } = view
  const editable = !state.readOnly
  const only = (when: boolean, items: MenuItem[]) => (when ? items : [])
  const isFolded = folds && state.field(closed).size > 0
  return [
    ...only(hosts.length > 0, [...hosts, '-']),
    ...only(editable, [
      { label: t('CODE_Menu_Undo'), shortcut: 'Ctrl+Z', disabled: !undoDepth(state), onselect: () => undo(view) },
      { label: t('CODE_Menu_Redo'), shortcut: 'Ctrl+Y', disabled: !redoDepth(state), onselect: () => redo(view) },
      '-',
      { label: t('CODE_Menu_Cut'), shortcut: 'Ctrl+X', onselect: () => document.execCommand('cut') },
    ]),
    { label: t('CODE_Menu_Copy'), shortcut: 'Ctrl+C', onselect: () => document.execCommand('copy') },
    ...only(editable, [{ label: t('CODE_Menu_Paste'), shortcut: 'Ctrl+V', onselect: () => void paste(core) }]),
    '-',
    { label: t('CODE_Menu_Select_All'), shortcut: 'Ctrl+A', onselect: () => selectAll(view) },
    ...only(editable && !!state.facet(languageOf)?.lineComment, [
      { label: t('CODE_Menu_Toggle_Comment'), shortcut: 'Ctrl+/', onselect: () => toggleComment(view) },
    ]),
    '-',
    { label: t('CODE_Menu_Find'), shortcut: 'Ctrl+F', onselect: () => finder.show(false) },
    ...only(editable, [{ label: t('CODE_Menu_Replace'), shortcut: 'Ctrl+H', onselect: () => finder.show(true) }]),
    {
      label: t('CODE_Menu_Go_To_Bracket'),
      shortcut: 'Ctrl+Shift+\\',
      disabled: matchingPlace(state) === null,
      onselect: () => goToBracket(view),
    },
    ...only(folds, [
      '-',
      {
        label: t('CODE_Menu_Fold'),
        shortcut: 'Ctrl+Shift+[',
        disabled: folds && foldRanges(state).headerFor(line) === null,
        onselect: () => foldAt(view, line),
      },
      {
        label: t('CODE_Menu_Unfold'),
        shortcut: 'Ctrl+Shift+]',
        disabled: !isFolded,
        onselect: () => unfoldAt(view, line),
      },
      { label: t('CODE_Menu_Fold_All'), onselect: () => foldAll(view) },
      { label: t('CODE_Menu_Unfold_All'), disabled: !isFolded, onselect: () => unfoldAll(view) },
    ]),
  ]
}

/** The page may not read the clipboard, so Rust does. Then it is a paste like any other. */
async function paste(core: Core) {
  const { view } = core
  const { doc } = view.state
  const text = await platform.readClipboard()
  // Another program can keep the clipboard to itself for a while, and by then another text can be shown
  if (!text || !core.focused || view.state.doc !== doc) return
  const clipboardData = new DataTransfer()
  clipboardData.setData('text/plain', text)
  view.contentDOM.dispatchEvent(new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true }))
}
