/** The commands that change text, by the rules of CodeEditorState.cs. Every caret takes part in each. */
import {
  EditorSelection,
  EditorState,
  Facet,
  type ChangeSpec,
  type SelectionRange,
  type StateCommand,
  type Text,
  type TransactionSpec,
} from '@codemirror/state'
import { clamp, indentOf, screenColumn, wordLeft, wordRight } from './text'
import { languageOf } from './tokens'

/** Tab types spaces. */
export const spacesForTab = Facet.define<boolean, boolean>({ combine: (values) => values[0] ?? false })

const repeat = (what: string, count: number) => what.repeat(Math.max(0, count))

/** A command that does nothing in a read-only text. `edit` gives nothing when there is nothing to change. */
const command =
  (edit: (state: EditorState) => TransactionSpec | null | undefined): StateCommand =>
  ({ state, dispatch }) => {
    const spec = state.readOnly ? null : edit(state)
    if (spec) dispatch(state.update(spec, { scrollIntoView: true }))
    // The key is used in any case, so that it does nothing else
    return true
  }

/** Changes lines without touching the carets: one where something is put in stays before it. */
function changed(state: EditorState, changes: ChangeSpec[], userEvent: string): TransactionSpec | null {
  if (!changes.length) return null
  const set = state.changes(changes)
  const { ranges, mainIndex } = state.selection
  const carets = ranges.map(({ anchor, head }) => EditorSelection.range(set.mapPos(anchor, -1), set.mapPos(head, -1)))
  return { changes: set, selection: EditorSelection.create(carets, mainIndex), userEvent }
}

/** The lines a caret covers, from 1. A selection that ends at the start of a line leaves that line out. */
function covered(doc: Text, range: SelectionRange): { first: number; last: number } {
  const first = doc.lineAt(range.from).number
  const end = doc.lineAt(range.to)
  return { first, last: range.to === end.from && end.number > first ? end.number - 1 : end.number }
}

/** Those of all carets. Neighbours are one block. */
function blocks({ doc, selection }: EditorState): { first: number; last: number }[] {
  const found: { first: number; last: number }[] = []
  for (const range of selection.ranges) {
    const { first, last } = covered(doc, range)
    const top = found.at(-1)
    if (top && first <= top.last + 1) top.last = Math.max(top.last, last)
    else found.push({ first, last })
  }
  return found
}

const coveredLines = (state: EditorState) =>
  blocks(state).flatMap(({ first, last }) =>
    Array.from({ length: last - first + 1 }, (_, at) => state.doc.line(first + at)),
  )

/** The indentation of the line, but not more than is before the caret. */
export const newLine = command((state) => ({
  ...state.changeByRange(({ from, to }) => {
    const line = state.doc.lineAt(from)
    const indent = indentOf(line.text).slice(0, from - line.from)
    return {
      changes: { from, to, insert: state.toText(`\n${indent}`) },
      range: EditorSelection.cursor(from + 1 + indent.length),
    }
  }),
  userEvent: 'input.type',
}))

export const tab = command((state) => {
  const { doc, tabSize, selection } = state
  const spaces = state.facet(spacesForTab)
  if (selection.ranges.some(({ from, to }) => doc.lineAt(from).number !== doc.lineAt(to).number)) {
    const insert = spaces ? repeat(' ', tabSize) : '\t'
    const lines = coveredLines(state).filter((line) => line.length)
    return changed(
      state,
      lines.map(({ from }) => ({ from, insert })),
      'input.indent',
    )
  }
  return {
    ...state.changeByRange(({ from, to }) => {
      const line = doc.lineAt(from)
      const column = screenColumn(line.text, from - line.from, tabSize)
      const insert = spaces ? repeat(' ', tabSize - (column % tabSize)) : '\t'
      return { changes: { from, to, insert }, range: EditorSelection.cursor(from + insert.length) }
    }),
    userEvent: 'input.type',
  }
})

/** Takes one tab, or up to a tab's width of spaces, from the start of each line. */
export const outdent = command((state) =>
  changed(
    state,
    coveredLines(state).flatMap(({ from, text }) => {
      const length = text.startsWith('\t') ? 1 : Math.min(/^ */.exec(text)![0].length, state.tabSize)
      return length ? [{ from, to: from + length }] : []
    }),
    'delete.dedent',
  ),
)

/** Deletes the selections, or from each caret to a place that `target` tells. */
const deleting = (userEvent: string, target: (state: EditorState, caret: number) => number) =>
  command((state) => {
    const edit = state.changeByRange((range) => {
      const to = range.empty ? target(state, range.head) : range.to
      const from = Math.min(range.from, to)
      return { changes: { from, to: Math.max(range.from, to) }, range: EditorSelection.cursor(from) }
    })
    return edit.changes.empty ? null : { ...edit, userEvent }
  })

export const deleteWordBefore = deleting('delete.backward', (state, caret) => wordFrom(state, caret, -1))
export const deleteWordAfter = deleting('delete.forward', (state, caret) => wordFrom(state, caret, 1))

/** Where a word ends that way. At the end of a line only to the next one. */
export function wordFrom({ doc }: EditorState, caret: number, direction: 1 | -1): number {
  const line = doc.lineAt(caret)
  const column = caret - line.from
  if (direction < 0) return column ? line.from + wordLeft(line.text, column) : Math.max(0, caret - 1)
  return column < line.length ? line.from + wordRight(line.text, column) : Math.min(doc.length, caret + 1)
}

/** With spaces for tabs, Backspace in the indentation goes back to the last tab stop. Does nothing elsewhere. */
export const deleteIndent: StateCommand = ({ state, dispatch }) => {
  const { doc, tabSize, selection } = state
  const { head, empty } = selection.main
  const line = doc.lineAt(head)
  const before = line.text.slice(0, head - line.from)
  if (state.readOnly || !state.facet(spacesForTab) || selection.ranges.length > 1 || !empty) return false
  if (!/^ +$/.test(before)) return false
  const from = head - (before.length % tabSize || Math.min(tabSize, before.length))
  dispatch(state.update({ changes: { from, to: head }, userEvent: 'delete.backward', scrollIntoView: true }))
  return true
}

/** Takes the comment marks away if all lines have one, else puts one before each. Blank lines don't count. */
export const toggleComment = command((state) => {
  const mark = state.facet(languageOf)?.lineComment
  if (!mark) return null
  const lines = coveredLines(state).filter(({ text }) => /\S/.test(text))
  const indents = lines.map(({ text }) => indentOf(text).length)
  if (lines.every(({ text }, at) => text.startsWith(mark, indents[at]))) {
    const remove = lines.map((line, at) => {
      const from = line.from + indents[at]!
      const end = indents[at]! + mark.length
      return { from, to: line.from + end + (line.text[end] === ' ' ? 1 : 0) }
    })
    return changed(state, remove, 'delete.comment')
  }
  const column = Math.min(...indents)
  return changed(
    state,
    lines.map(({ from }) => ({ from: from + column, insert: `${mark} ` })),
    'input.comment',
  )
})

/** Copies the lines below themselves, and the carets go there. */
export const duplicateLines = command((state) => {
  const { doc, selection } = state
  const changes: ChangeSpec[] = []
  const shifts = blocks(state).map(({ first, last }) => {
    const from = doc.line(first).from
    const { to } = doc.line(last)
    changes.push({ from: to, insert: state.toText('\n').append(doc.slice(from, to)) })
    return { from, to, length: to - from + 1 }
  })
  const carets = selection.ranges.map(({ anchor, head, from }) => {
    // The copies above it, and its own
    const shift = shifts.reduce((sum, block) => (block.from <= from ? sum + block.length : sum), 0)
    return EditorSelection.range(anchor + shift, head + shift)
  })
  return { changes, selection: EditorSelection.create(carets, selection.mainIndex), userEvent: 'input.copyline' }
})

export const deleteLines = command((state) => {
  const { doc } = state
  const changes = blocks(state).map(({ first, last }) => {
    // With the line break after them, or at the end of the text the one before
    if (last < doc.lines) return { from: doc.line(first).from, to: doc.line(last + 1).from }
    return { from: first > 1 ? doc.line(first).from - 1 : 0, to: doc.length }
  })
  const set = state.changes(changes)
  return {
    changes: set,
    selection: sameColumns(state, set.apply(doc), (at) => set.mapPos(at)),
    userEvent: 'delete.line',
  }
})

/** Carets in the column they had, on the line their own went to. */
function sameColumns({ doc, selection }: EditorState, after: Text, moved: (at: number) => number): EditorSelection {
  const carets = selection.ranges.map(({ head }) => {
    const line = after.lineAt(moved(head))
    return EditorSelection.cursor(line.from + clamp(head - doc.lineAt(head).from, 0, line.length))
  })
  return EditorSelection.create(carets, selection.mainIndex)
}

/** Cutting without a selection takes the lines. CodeMirror puts the caret at the start of the next one. */
export const cutKeepsColumn = EditorState.transactionFilter.of((tr) => {
  const { startState, newDoc, changes } = tr
  if (!tr.isUserEvent('delete.cut') || startState.selection.ranges.some((range) => !range.empty)) return tr
  return [tr, { selection: sameColumns(startState, newDoc, (at) => changes.mapPos(at)), sequential: true }]
})
