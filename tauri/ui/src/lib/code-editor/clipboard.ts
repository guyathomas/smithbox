/**
 * Copying and cutting without a selection take whole lines, each with its line break (CodeEditorState.cs). CodeMirror leaves the
 * last one out, and what is pasted elsewhere then runs into the text after it. Here too they are pasted above the caret's line.
 */
import type { EditorState } from '@codemirror/state'
import { EditorView } from '@codemirror/view'
import { platform } from '$lib/api'
import { report } from '$lib/shell/report'
import { deleteLines, linesOf } from './edits'

/** The lines that were copied last, in any of the editors. */
let copied: string | undefined

const nothingSelected = ({ state }: EditorView) => state.selection.ranges.every(({ empty }) => empty)

// The system can take time to answer. Keep a late cut or paste out of a
// different text, a different selection, or an editor that has lost focus.
const stillHere = (view: EditorView, { doc, selection }: EditorState) =>
  view.hasFocus && !view.state.readOnly && view.state.doc === doc && view.state.selection.eq(selection)

// A webview can deny execCommand or deliver a clipboard event without
// writable data. Wait for the system clipboard before removing any text.
async function write(view: EditorView, cut: boolean) {
  const { state } = view
  const selected = state.selection.ranges.filter((range) => !range.empty)
  const text = selected.length
    ? selected.map(({ from, to }) => state.sliceDoc(from, to)).join(state.lineBreak)
    : linesOf(state)
  await platform.writeClipboard(text)
  copied = selected.length ? undefined : text
  if (!cut || state.readOnly || !stillHere(view, state)) return
  if (!selected.length) deleteLines(view)
  else view.dispatch({ changes: selected, userEvent: 'delete.cut', scrollIntoView: true })
}

export function copyFromMenu(view: EditorView, cut: boolean) {
  const type = cut ? 'cut' : 'copy'
  let delivered = false
  const seen = () => {
    delivered = true
  }
  view.contentDOM.addEventListener(type, seen, true)
  try {
    if (document.execCommand(type)) return
  } catch {
    // Some webviews throw instead of returning false.
  } finally {
    view.contentDOM.removeEventListener(type, seen, true)
  }
  if (!delivered) void write(view, cut).catch(report)
}

function copy(event: ClipboardEvent, view: EditorView): boolean {
  if (!event.clipboardData) {
    void write(view, event.type === 'cut').catch(report)
    return true
  }
  copied = nothingSelected(view) ? linesOf(view.state) : undefined
  if (copied === undefined) return false
  event.clipboardData.setData('text/plain', copied)
  if (event.type === 'cut') deleteLines(view)
  return true
}

/** The page may not read the clipboard, so Rust does. Then it is a paste like any other. */
export function pasteFromClipboard(view: EditorView) {
  const { state } = view
  if (state.readOnly) return
  void platform
    .readClipboard()
    .then((text) => {
      if (!text || !stillHere(view, state)) return
      const clipboardData = new DataTransfer()
      clipboardData.setData('text/plain', text)
      const event = new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true })
      if (event.clipboardData) view.contentDOM.dispatchEvent(event)
      else view.dispatch(state.replaceSelection(text), { userEvent: 'input.paste', scrollIntoView: true })
    })
    .catch(report)
}

function paste({ clipboardData }: ClipboardEvent, view: EditorView): boolean {
  if (!clipboardData) {
    pasteFromClipboard(view)
    return true
  }
  const { state } = view
  const text = state.toText(clipboardData.getData('text/plain'))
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
