/** Texts with their carets written into them, for tests of the logic. */
import { EditorSelection, EditorState, type Extension, type StateCommand } from '@codemirror/state'
import { spacesForTab } from '../edits'
import { languageOf, tokensOf } from '../tokens'
import type { Language } from '../types'

export interface Options {
  language?: Language | null
  tabSize?: number
  spaces?: boolean
  extra?: Extension
}

/** `|` is a caret. `<<` and `>>` go around a selection, with the caret at its end. */
export function stateOf(marked: string, { language = null, tabSize = 4, spaces = false, extra = [] }: Options = {}) {
  let doc = ''
  let open = 0
  const ranges = []
  for (const part of marked.split(/(\||<<|>>)/)) {
    if (part === '|') ranges.push(EditorSelection.cursor(doc.length))
    else if (part === '<<') open = doc.length
    else if (part === '>>') ranges.push(EditorSelection.range(open, doc.length))
    else doc += part
  }
  return EditorState.create({
    doc,
    selection: ranges.length ? EditorSelection.create(ranges, ranges.length - 1) : undefined,
    extensions: [
      EditorState.allowMultipleSelections.of(true),
      EditorState.tabSize.of(tabSize),
      spacesForTab.of(spaces),
      languageOf.of(language),
      tokensOf,
      extra,
    ],
  })
}

/** The other way round. */
export function marked(state: EditorState): string {
  const text = state.doc.toString()
  let result = ''
  let at = 0
  for (const { from, to, empty } of state.selection.ranges) {
    result += text.slice(at, from) + (empty ? '|' : `<<${text.slice(from, to)}>>`)
    at = to
  }
  return result + text.slice(at)
}

/** What a command makes of a text. */
export function run(command: StateCommand, before: string, options?: Options): string {
  let state = stateOf(before, options)
  command({ state, dispatch: (tr) => (state = tr.state) })
  return marked(state)
}
