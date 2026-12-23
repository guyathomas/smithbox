/** Which edits are undone together (CodeUndoStack.cs), over CodeMirror's history. */
import * as commands from '@codemirror/commands'
import { history, invertedEffects, isolateHistory } from '@codemirror/commands'
import {
  Compartment,
  EditorState,
  StateEffect,
  StateField,
  Transaction,
  type EditorSelection,
  type Extension,
  type StateCommand,
} from '@codemirror/state'
import type { EditorView } from '@codemirror/view'
import { classOf } from './text'

interface LastEdit {
  kind: 'typing' | 'backspace' | 'delete' | undefined
  /** The last character it put in. */
  char: string
}

function kindOf(tr: Transaction): LastEdit['kind'] {
  if (tr.isUserEvent('input.type')) return 'typing'
  if (tr.isUserEvent('delete.backward')) return 'backspace'
  return tr.isUserEvent('delete.forward') ? 'delete' : undefined
}

/** The ends of what was typed at the first caret. */
function typed(tr: Transaction): { first: string; last: string } {
  let text = ''
  tr.changes.iterChanges((_fromA, _toA, _fromB, _toB, inserted) => (text ||= inserted.toString()))
  return { first: text.at(0) ?? '', last: text.at(-1) ?? '' }
}

const lastEdit = StateField.define<LastEdit>({
  create: () => ({ kind: undefined, char: '' }),
  update: (value, tr) => (tr.docChanged ? { kind: kindOf(tr), char: typed(tr).last } : value),
})

const isSpace = (char: string) => char !== '' && classOf(char) === 'space'

/**
 * Typing, Backspace and Delete go on in the same step, each only with its own kind. A word typed after white space starts a new
 * one: `local x = 1` is undone as `local `, `x `, `= `, `1`. Everything else is a step of its own.
 */
const newSteps = EditorState.transactionExtender.of((tr) => {
  if (!tr.docChanged) return null
  const last = tr.startState.field(lastEdit)
  const kind = kindOf(tr)
  const word = kind === 'typing' && isSpace(last.char) && !isSpace(typed(tr).first)
  if (kind && kind === last.kind && !word) return null
  return { annotations: isolateHistory.of('before') }
})

/** The carets before and after an edit. CodeMirror's history only knows the first, and after a redo it selects what it put in. */
const carets = StateEffect.define<{ before: EditorSelection; after: EditorSelection }>()

const keepCarets = invertedEffects.of((tr) => {
  // Undoing and redoing hand on what the edits have left, the newest first
  const kept = tr.effects.filter((effect) => effect.is(carets))
  if (kept.length || !tr.docChanged) return kept
  return [carets.of({ before: tr.startState.selection, after: tr.newSelection })]
})

const place = new Compartment()

// CodeMirror also asks that an edit touches the one before. Moving the caret ends a step anyway
const steps = (): Extension => history({ minDepth: 10_000, newGroupDelay: 1501, joinToEvent: () => true })

export const undoSteps = [place.of(steps()), keepCarets, lastEdit, newSteps]

const withCarets =
  (command: StateCommand, selected: (tr: Transaction) => EditorSelection | undefined): StateCommand =>
  ({ state, dispatch }) =>
    command({
      state,
      dispatch: (tr) => dispatch(state.update(tr, { selection: selected(tr), sequential: true, filter: false })),
    })

export const undo = withCarets(
  commands.undo,
  ({ effects }) => effects.findLast((effect) => effect.is(carets))?.value.before,
)
export const redo = withCarets(commands.redo, ({ effects }) => effects.find((effect) => effect.is(carets))?.value.after)

/** What comes next is a step of its own, also when it is typed at once. */
export const sealStep = (view: EditorView) => view.dispatch({ annotations: isolateHistory.of('full') })

/** Forgets every step. CodeMirror has no command for it, but a history that is put in again is empty. */
export function clearSteps(view: EditorView) {
  view.dispatch({ effects: place.reconfigure([]) })
  view.dispatch({ effects: place.reconfigure(steps()) })
}
