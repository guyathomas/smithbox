/** The right-click menu (CodeEditorWidget.cs). What can never be used in this text is left out. */
import { redo, redoDepth, undo, undoDepth } from '@codemirror/commands'
import type { EditorView } from '@codemirror/view'
import { platform } from '$lib/api'
import { t, type MenuItem } from '$lib/kit'
import { goToBracket, matchingPlace } from './brackets'
import type { Core } from './core.svelte'
import { toggleComment } from './edits'
import { closed, foldAll, foldAt, foldRanges, unfoldAll, unfoldAt } from './folds'
import { selectAll } from './moves'
import { languageOf } from './tokens'

interface Where {
  /** The entries of the one who uses the editor. */
  hosts: MenuItem[]
  /** The line that was pressed, from 0. */
  line: number
  folds: boolean
}

export function menuItems({ view, finder }: Core, { hosts, line, folds }: Where): MenuItem[] {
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
    ...only(editable, [{ label: t('CODE_Menu_Paste'), shortcut: 'Ctrl+V', onselect: () => void paste(view) }]),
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
async function paste(view: EditorView) {
  const text = await platform.readClipboard()
  if (!text) return
  const clipboardData = new DataTransfer()
  clipboardData.setData('text/plain', text)
  view.contentDOM.dispatchEvent(new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true }))
}
