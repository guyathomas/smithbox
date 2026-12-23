/** Arabic and other text from right to left, in the text boxes. The browser joins the letters and orders the words. */
import type { Range } from '@codemirror/state'
import {
  Decoration,
  Direction,
  EditorView,
  ViewPlugin,
  type DecorationSet,
  type PluginValue,
  type ViewUpdate,
} from '@codemirror/view'

const RIGHT_TO_LEFT = /[\u0590-\u08ff\ufb1d-\ufdff\ufe70-\ufefc]/
const TAG = /<[^<>]*>/g

const line = Decoration.line({ attributes: { dir: 'rtl' } })
// Without it the signs of a tag change places with the words beside it
const tag = Decoration.mark({
  attributes: { dir: 'ltr', style: 'unicode-bidi: isolate' },
  bidiIsolate: Direction.LTR,
  inclusive: false,
})

class Directions implements PluginValue {
  lines: DecorationSet = Decoration.none
  tags: DecorationSet = Decoration.none

  constructor(view: EditorView) {
    this.read(view)
  }

  update({ docChanged, viewportChanged, view }: ViewUpdate) {
    if (docChanged || viewportChanged) this.read(view)
  }

  private read({ state, visibleRanges }: EditorView) {
    const lines = new Map<number, string>()
    for (const { from, to } of visibleRanges) {
      for (let at = from; at <= to;) {
        const { from: start, to: end, text } = state.doc.lineAt(at)
        if (RIGHT_TO_LEFT.test(text)) lines.set(start, text)
        at = end + 1
      }
    }
    const tags: Range<Decoration>[] = []
    for (const [from, text] of lines) {
      for (const { 0: found, index } of text.matchAll(TAG)) {
        if (!RIGHT_TO_LEFT.test(found)) tags.push(tag.range(from + index, from + index + found.length))
      }
    }
    this.lines = Decoration.set([...lines.keys()].map((from) => line.range(from)))
    this.tags = Decoration.set(tags)
  }
}

/** A line with any right-to-left character goes from right to left as a whole, as in the C#. */
export const lineDirections = [
  EditorView.perLineTextDirection.of(true),
  ViewPlugin.fromClass(Directions, {
    decorations: ({ lines }) => lines,
    provide(plugin) {
      const tags = (view: EditorView) => view.plugin(plugin)?.tags ?? Decoration.none
      return [EditorView.outerDecorations.of(tags), EditorView.bidiIsolatedRanges.of(tags)]
    },
  }),
]
