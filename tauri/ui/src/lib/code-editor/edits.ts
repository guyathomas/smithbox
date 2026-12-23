/** The commands that change text, by the rules of CodeEditorState.cs. Every caret takes part in each. */
import {
  EditorSelection,
  Facet,
  findClusterBreak,
  type ChangeSpec,
  type EditorState,
  type SelectionRange,
  type StateCommand,
  type Text,
  type TransactionSpec,
} from '@codemirror/state'
import { indentOf, offsetIn, screenColumn, wordLeft, wordRight } from './text'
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

/** With spaces for tabs, Backspace in the indentation goes back to the last tab stop. */
export const deleteBefore = deleting('delete.backward', (state, caret) => {
  const { from, text } = state.doc.lineAt(caret)
  const before = text.slice(0, caret - from)
  if (!before) return Math.max(0, caret - 1)
  if (state.facet(spacesForTab) && /^ +$/.test(before)) return caret - (before.length % state.tabSize || state.tabSize)
  // Marks over a letter go one by one
  return from + findClusterBreak(text, before.length, false, false)
})
export const deleteAfter = deleting('delete.forward', ({ doc }, caret) => {
  const { from, to, text } = doc.lineAt(caret)
  return caret < to ? from + findClusterBreak(text, caret - from) : Math.min(doc.length, caret + 1)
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

/** What copying without a selection takes. */
export const linesOf = (state: EditorState) =>
  blocks(state)
    .map(({ first, last }) => `${state.sliceDoc(state.doc.line(first).from, state.doc.line(last).to)}\n`)
    .join('')

/** The carets keep their columns on the lines that move up. */
export const deleteLines = command((state) => {
  const { doc, selection } = state
  const changes = blocks(state).map(({ first, last }) => {
    // With the line break after them, or at the end of the text the one before
    if (last < doc.lines) return { from: doc.line(first).from, to: doc.line(last + 1).from }
    return { from: first > 1 ? doc.line(first).from - 1 : 0, to: doc.length }
  })
  const set = state.changes(changes)
  const after = set.apply(doc)
  const carets = selection.ranges.map(({ head }) =>
    EditorSelection.cursor(offsetIn(after.lineAt(set.mapPos(head)), head - doc.lineAt(head).from)),
  )
  return { changes: set, selection: EditorSelection.create(carets, selection.mainIndex), userEvent: 'delete.line' }
})
