import type { EditorState } from '@codemirror/state'
import {
  Decoration,
  ViewPlugin,
  type Command,
  type DecorationSet,
  type EditorView,
  type ViewUpdate,
} from '@codemirror/view'
import { tokensOf } from './tokens'

const OPEN = '([{'
const CLOSE = ')]}'
/** How many lines a search goes each way, so that a lone bracket in a huge file stays cheap. */
const REACH = 3000

export interface BracketPair {
  at: number
  /** Null: there is none within reach. */
  match: number | null
}

/** The bracket before the caret, or else the one after it, with its match. Those in strings and comments don't count. */
export function bracketsAt(state: EditorState, caret: number, reach = REACH): BracketPair | null {
  const line = state.doc.lineAt(caret)
  const tokens = state.field(tokensOf)
  for (const at of [caret - 1, caret]) {
    const char = line.text[at - line.from]
    if (char === undefined || !(OPEN + CLOSE).includes(char)) continue
    if (tokens.isCode(line.number - 1, at - line.from)) return { at, match: matchOf(state, at, reach) }
  }
  return null
}

/** Counts only brackets of the same kind, as the C# does. */
function matchOf(state: EditorState, at: number, reach: number): number | null {
  const { doc } = state
  const tokens = state.field(tokensOf)
  const first = doc.lineAt(at)
  const own = first.text[at - first.from]!
  const step = OPEN.includes(own) ? 1 : -1
  const other = step > 0 ? CLOSE[OPEN.indexOf(own)]! : OPEN[CLOSE.indexOf(own)]!
  const last = Math.max(1, Math.min(first.number + step * reach, doc.lines))
  let depth = 0
  let column = at - first.from + step
  for (let number = first.number; ; number += step) {
    const line = number === first.number ? first : doc.line(number)
    if (number !== first.number) column = step > 0 ? 0 : line.length - 1
    for (; column >= 0 && column < line.length; column += step) {
      const char = line.text[column]
      if ((char !== own && char !== other) || !tokens.isCode(number - 1, column)) continue
      if (char === own) depth++
      else if (depth-- === 0) return line.from + column
    }
    if (number === last) return null
  }
}

const pair = Decoration.mark({ class: 'code-bracket' })
const lone = Decoration.mark({ class: 'code-bracket-lone' })

function boxes(view: EditorView): DecorationSet {
  const { main } = view.state.selection
  const found = view.hasFocus && main.empty ? bracketsAt(view.state, main.head) : null
  if (!found) return Decoration.none
  if (found.match === null) return Decoration.set(lone.range(found.at, found.at + 1))
  return Decoration.set(
    [found.at, found.match].map((at) => pair.range(at, at + 1)),
    true,
  )
}

/** Boxes around the bracket at the caret and its match, while the text has the keyboard. */
export const bracketBoxes = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet
    constructor(view: EditorView) {
      this.decorations = boxes(view)
    }
    update(update: ViewUpdate) {
      if (update.docChanged || update.selectionSet || update.focusChanged) this.decorations = boxes(update.view)
    }
  },
  { decorations: (plugin) => plugin.decorations },
)

/** Past the match if the caret is past its bracket, else before it, so that going again comes back. */
export function matchingPlace(state: EditorState): number | null {
  const { head } = state.selection.main
  const found = bracketsAt(state, head)
  return found && found.match !== null ? found.match + (found.at < head ? 1 : 0) : null
}

export const goToBracket: Command = (view) => {
  const at = matchingPlace(view.state)
  if (at !== null) view.dispatch({ selection: { anchor: at }, scrollIntoView: true, userEvent: 'select.bracket' })
  return true
}
