/**
 * Copying and cutting without a selection take whole lines, each with its line break (CodeEditorState.cs). CodeMirror leaves the
 * last one out, and what is pasted elsewhere then runs into the text after it. Here too they are pasted above the caret's line.
 */
import { EditorView } from '@codemirror/view'
import { deleteLines, linesOf } from './edits'

/** The lines that were copied last, in any of the editors. */
let copied: string | undefined

const nothingSelected = ({ state }: EditorView) => state.selection.ranges.every(({ empty }) => empty)

function copy(event: ClipboardEvent, view: EditorView): boolean {
  copied = nothingSelected(view) ? linesOf(view.state) : undefined
  if (copied === undefined) return false
  event.clipboardData?.setData('text/plain', copied)
  if (event.type === 'cut') deleteLines(view)
  return true
}

function paste({ clipboardData }: ClipboardEvent, view: EditorView): boolean {
  const { state } = view
  const text = state.toText(clipboardData?.getData('text/plain') ?? '')
  if (copied === undefined || text.toString() !== copied || state.readOnly || !nothingSelected(view)) return false
  const lines = new Set(state.selection.ranges.map(({ head }) => state.doc.lineAt(head).from))
  const changes = state.changes([...lines].map((from) => ({ from, insert: text })))
  view.dispatch({
    changes,
    selection: state.selection.map(changes, 1),
    userEvent: 'input.paste',
    scrollIntoView: true,
  })
  return true
}

export const clipboard = EditorView.domEventHandlers({ copy, cut: copy, paste })
