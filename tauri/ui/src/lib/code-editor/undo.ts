/** Which edits are undone together (CodeUndoStack.cs), over CodeMirror's history. */
import { history, isolateHistory } from '@codemirror/commands'
import { Compartment, EditorState, StateField, Transaction, type Extension } from '@codemirror/state'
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

const place = new Compartment()

// CodeMirror also asks that an edit touches the one before. Moving the caret ends a step anyway
const steps = (): Extension => history({ minDepth: 10_000, newGroupDelay: 1501, joinToEvent: () => true })

export const undoSteps = [place.of(steps()), lastEdit, newSteps]

/** What comes next is a step of its own, also when it is typed at once. */
export const sealStep = (view: EditorView) => view.dispatch({ annotations: isolateHistory.of('full') })

/** Forgets every step. CodeMirror has no command for it, but a history that is put in again is empty. */
export function clearSteps(view: EditorView) {
  view.dispatch({ effects: place.reconfigure([]) })
  view.dispatch({ effects: place.reconfigure(steps()) })
}
