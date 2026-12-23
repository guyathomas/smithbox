/** Moving the carets, as far as CodeMirror does it by other rules than the C#, and past closed folds. */
import { cursorLineDown, cursorLineUp, cursorPageDown, cursorPageUp } from '@codemirror/commands'
import { EditorSelection, EditorState, Transaction, type SelectionRange } from '@codemirror/state'
import { Direction, type Command, type EditorView } from '@codemirror/view'
import { wordFrom } from './edits'
import { hiddenAround } from './folds'

/** Moves every caret. What is selected goes, unless it is extended. */
function move(view: EditorView, extend: boolean, userEvent: string, to: (range: SelectionRange) => SelectionRange) {
  const { selection } = view.state
  const carets = selection.ranges.map((range) => {
    const moved = to(range)
    if (!extend) return moved
    return EditorSelection.range(range.anchor, moved.head, moved.goalColumn, moved.bidiLevel ?? undefined)
  })
  const next = EditorSelection.create(carets, selection.mainIndex)
  if (!next.eq(selection, true)) view.dispatch({ selection: next, scrollIntoView: true, userEvent })
  return true
}

/** Over what a closed fold hides: on to the next line that is shown, or back to the fold's first. */
function stepOver(state: EditorState, range: SelectionRange, forward: boolean): SelectionRange {
  const hidden = hiddenAround(state, range.head)
  if (!hidden) return range
  return EditorSelection.cursor(forward ? Math.min(hidden.to + 1, state.doc.length) : hidden.from)
}

const sideways =
  (
    right: boolean,
    extend: boolean,
    step: (view: EditorView, from: SelectionRange, forward: boolean) => SelectionRange,
  ) =>
  (view: EditorView) =>
    move(view, extend, 'select.step', (range) => {
      const forward = right === (view.textDirectionAt(range.head) === Direction.LTR)
      if (!range.empty && !extend) return EditorSelection.cursor(forward ? range.to : range.from)
      return stepOver(view.state, step(view, range, forward), forward)
    })

const byChar = (view: EditorView, range: SelectionRange, forward: boolean) => view.moveByChar(range, forward)
const byWord = (view: EditorView, { head }: SelectionRange, forward: boolean) =>
  EditorSelection.cursor(wordFrom(view.state, head, forward ? 1 : -1))

export const charLeft = (extend: boolean): Command => sideways(false, extend, byChar)
export const charRight = (extend: boolean): Command => sideways(true, extend, byChar)
export const wordLeftward = (extend: boolean): Command => sideways(false, extend, byWord)
export const wordRightward = (extend: boolean): Command => sideways(true, extend, byWord)

/** Up from where a selection starts and down from where it ends. CodeMirror's own commands would stop there. */
const vertically =
  (command: Command, down: boolean): Command =>
  (view) => {
    const { ranges, mainIndex } = view.state.selection
    if (ranges.some(({ empty }) => !empty)) {
      const carets = ranges.map((range) => (range.empty ? range : EditorSelection.cursor(down ? range.to : range.from)))
      view.dispatch({ selection: EditorSelection.create(carets, mainIndex), userEvent: 'select' })
    }
    return command(view)
  }

export const lineUp = vertically(cursorLineUp, false)
export const lineDown = vertically(cursorLineDown, true)
export const pageUp = vertically(cursorPageUp, false)
export const pageDown = vertically(cursorPageDown, true)

/** To the start or the end of the text, with one caret. */
export const toEnd =
  (end: boolean, extend: boolean): Command =>
  (view) => {
    const { doc, selection } = view.state
    const at = end ? doc.length : 0
    const to = extend ? EditorSelection.range(selection.main.anchor, at) : EditorSelection.cursor(at)
    view.dispatch({ selection: to, scrollIntoView: true, userEvent: 'select.end' })
    return true
  }

export const selectAll: Command = (view) => {
  view.dispatch({ selection: { anchor: 0, head: view.state.doc.length }, userEvent: 'select.all' })
  return true
}

/** The caret stays where it is, also out of sight. */
export const scrollLines =
  (count: number): Command =>
  (view) => {
    view.scrollDOM.scrollTop += count * view.defaultLineHeight
    return true
  }

/** A press beside the `...` of a fold, End and the arrows up and down stay on the line that is shown. */
export const outsideOfFolds = EditorState.transactionFilter.of((tr) => {
  const event = tr.annotation(Transaction.userEvent)
  if (!tr.selection || tr.docChanged || (event !== 'select' && event !== 'select.pointer')) return tr
  let inside = false
  const carets = tr.selection.ranges.map((range) => {
    const hidden = hiddenAround(tr.startState, range.head)
    if (!hidden) return range
    inside = true
    return range.empty
      ? EditorSelection.cursor(hidden.from, -1, undefined, range.goalColumn)
      : EditorSelection.range(range.anchor, hidden.from, range.goalColumn)
  })
  if (!inside) return tr
  return [tr, { selection: EditorSelection.create(carets, tr.selection.mainIndex), sequential: true }]
})
