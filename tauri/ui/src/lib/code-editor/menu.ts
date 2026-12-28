/** The right-click menu (CodeEditorWidget.cs). What can never be used in this text is left out. */
import { redoDepth, undoDepth } from '@codemirror/commands'
import { t, type MenuItem } from '$lib/kit'
import { goToBracket, matchingPlace } from './brackets'
import { copyFromMenu, pasteFromClipboard } from './clipboard'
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
  const modifier = navigator.platform.startsWith('Mac') ? 'Cmd' : 'Ctrl'
  const { state } = view
  const editable = !state.readOnly
  const only = (when: boolean, items: MenuItem[]) => (when ? items : [])
  const isFolded = folds && state.field(closed).size > 0
  return [
    ...only(hosts.length > 0, [...hosts, '-']),
    ...only(editable, [
      {
        label: t('CODE_Menu_Undo'),
        shortcut: `${modifier}+Z`,
        disabled: !undoDepth(state),
        onselect: () => undo(view),
      },
      {
        label: t('CODE_Menu_Redo'),
        shortcut: `${modifier}+Y`,
        disabled: !redoDepth(state),
        onselect: () => redo(view),
      },
      '-',
      { label: t('CODE_Menu_Cut'), shortcut: `${modifier}+X`, onselect: () => copyFromMenu(view, true) },
    ]),
    { label: t('CODE_Menu_Copy'), shortcut: `${modifier}+C`, onselect: () => copyFromMenu(view, false) },
    ...only(editable, [
      { label: t('CODE_Menu_Paste'), shortcut: `${modifier}+V`, onselect: () => pasteFromClipboard(view) },
    ]),
    '-',
    { label: t('CODE_Menu_Select_All'), shortcut: `${modifier}+A`, onselect: () => selectAll(view) },
    ...only(editable && !!state.facet(languageOf)?.lineComment, [
      { label: t('CODE_Menu_Toggle_Comment'), shortcut: `${modifier}+/`, onselect: () => toggleComment(view) },
    ]),
    '-',
    { label: t('CODE_Menu_Find'), shortcut: `${modifier}+F`, onselect: () => finder.show(false) },
    ...only(editable, [
      { label: t('CODE_Menu_Replace'), shortcut: finder.replaceShortcut.label, onselect: () => finder.show(true) },
    ]),
    {
      label: t('CODE_Menu_Go_To_Bracket'),
      shortcut: `${modifier}+Shift+\\`,
      disabled: matchingPlace(state) === null,
      onselect: () => goToBracket(view),
    },
    ...only(folds, [
      '-',
      {
        label: t('CODE_Menu_Fold'),
        shortcut: `${modifier}+Shift+[`,
        disabled: folds && foldRanges(state).headerFor(line) === null,
        onselect: () => foldAt(view, line),
      },
      {
        label: t('CODE_Menu_Unfold'),
        shortcut: `${modifier}+Shift+]`,
        disabled: !isFolded,
        onselect: () => unfoldAt(view, line),
      },
      { label: t('CODE_Menu_Fold_All'), onselect: () => foldAll(view) },
      { label: t('CODE_Menu_Unfold_All'), disabled: !isFolded, onselect: () => unfoldAll(view) },
    ]),
  ]
}
