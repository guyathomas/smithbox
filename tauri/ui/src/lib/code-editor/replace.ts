import { Transaction, type Text } from '@codemirror/state'
import { EditorView } from '@codemirror/view'
import { closeByPath, closed, closedPaths } from './folds'
import { offsetAt, posAt } from './text'
import { clearSteps } from './undo'

/** The user event of a text that came from outside. */
export const FROM_OUTSIDE = 'text'

/**
 * Puts another text into the editor; undo starts again. `rewritten`: it is the same document, so folds, caret and scroll stay as
 * far as they still fit. Else it is shown from its start.
 */
export function replaceText(view: EditorView, text: Text, rewritten: boolean, scroll: { top: number; left: number }) {
  const { state, scrollDOM } = view
  const { doc, selection } = state
  const scripted = state.field(closed, false) !== undefined
  // Only what is different, so that what is known about the rest can be kept
  const { from, to, end } = difference(doc, text)
  view.dispatch({
    changes: { from, to, insert: text.slice(from, end) },
    selection: { anchor: rewritten ? offsetAt(text, posAt(doc, selection.main.head)) : 0 },
    effects: scripted ? closeByPath.of(rewritten ? closedPaths(state) : new Set()) : [],
    annotations: Transaction.addToHistory.of(false),
    userEvent: FROM_OUTSIDE,
  })
  clearSteps(view)
  // After CodeMirror has moved it to keep the same text in sight
  view.requestMeasure({
    read: () => {},
    write: () => {
      scrollDOM.scrollTop = scroll.top
      scrollDOM.scrollLeft = scroll.left
    },
  })
}

function difference(before: Text, after: Text): { from: number; to: number; end: number } {
  const a = before.toString()
  const b = after.toString()
  const shorter = Math.min(a.length, b.length)
  let from = 0
  while (from < shorter && a.charCodeAt(from) === b.charCodeAt(from)) from++
  let same = 0
  while (same < shorter - from && a.charCodeAt(a.length - 1 - same) === b.charCodeAt(b.length - 1 - same)) same++
  return { from, to: a.length - same, end: b.length - same }
}
