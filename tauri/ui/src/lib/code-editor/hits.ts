/** What is under the mouse. */
import type { EditorState } from '@codemirror/state'
import type { EditorView } from '@codemirror/view'
import type { Anchor } from '$lib/kit'
import { classOf, posAt, runAt, viewOf } from './text'
import { tokensOf } from './tokens'
import type { Word } from './types'

/** Between two rows of text, where neither is quite hit. In pixels. */
const GAP = 4

/** The character at a place on the screen. */
export function charAt(view: EditorView, x: number, y: number): number | null {
  const near = view.posAtCoords({ x, y })
  if (near === null) return null
  for (const at of [near, near - 1]) {
    const box = at < 0 ? null : view.coordsForChar(at)
    if (box && x >= box.left && x < box.right && y >= box.top - GAP && y <= box.bottom + GAP) return at
  }
  return null
}

/** With offsets, to find it on the screen again. */
export interface Hit {
  from: number
  to: number
  word: Word
}

/** The word a character is part of: a whole string or number, else the run of one kind. Null in white space. */
export function wordAt(state: EditorState, offset: number): Hit | null {
  const { doc } = state
  const line = doc.lineAt(offset)
  const column = offset - line.from
  if (column >= line.length) return null
  const token = state.field(tokensOf).at(line.number - 1, column)
  const whole = token?.kind === 'string' || token?.kind === 'number'
  if (!whole && classOf(line.text[column]!) === 'space') return null
  const { start, end } = whole ? token : runAt(line.text, column)
  const text = line.text.slice(start, end)
  const from = line.from + start
  const to = line.from + end
  return {
    from,
    to,
    word: {
      from: posAt(doc, from),
      to: posAt(doc, to),
      text,
      kind: token?.kind ?? 'default',
      isWord: classOf(text[0]!) === 'word',
      doc: viewOf(doc),
    },
  }
}

export const sameHit = (a: Hit | null | undefined, b: Hit | null | undefined) =>
  a?.from === b?.from && a?.to === b?.to && a?.word.text === b?.word.text

/** The box around a part of a line. When it is wrapped, that of its first row. */
export function boxOf(view: EditorView, from: number, to: number): Anchor | undefined {
  const start = view.coordsAtPos(from, 1)
  if (!start) return undefined
  const end = view.coordsAtPos(to, -1)
  const right = end && end.top < start.bottom ? Math.max(end.right, start.right) : start.right
  return { left: Math.min(start.left, right), right, top: start.top, bottom: start.bottom }
}
