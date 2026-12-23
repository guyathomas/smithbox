/** How the text looks: only colours of the theme, and sizes that follow the UI scale. */
import type { EditorState, Text } from '@codemirror/state'
import { EditorSelection, RangeSetBuilder } from '@codemirror/state'
import { EditorView, GutterMarker, gutterLineClass, layer, RectangleMarker } from '@codemirror/view'

/** ImGui's own colour for selected text, which the themes don't have. */
const SELECTED = 'rgb(66 150 250 / 0.35)'
const faint = (percent: number) => `color-mix(in srgb, var(--kit-text) ${percent}%, transparent)`
const token = (name: string) => ({ color: `var(--ImGui_Code_${name})` })

export const theme = EditorView.theme({
  '&': {
    height: '100%',
    color: 'var(--kit-text)',
    fontSize: 'var(--kit-size)',
    // Their colour for what is outside of any text
    '--code-dim': faint(45),
  },
  '&.cm-focused': { outline: 'none' },
  '.cm-scroller': {
    fontFamily: 'var(--kit-mono)',
    lineHeight: '1.35',
    outline: 'none',
  },
  '.cm-content': { padding: '0.15rem 0', caretColor: 'var(--kit-text)' },
  '.cm-line': { padding: '0 4ch 0 0.75ch' },
  '.cm-cursor': { borderLeft: 'max(1px, 0.08rem) solid var(--kit-text)', marginLeft: '-0.04rem' },
  '& .cm-selectionBackground, &.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground': {
    background: SELECTED,
  },
  '.code-row': { background: 'color-mix(in srgb, var(--ImGui_Selection) 25%, transparent)' },

  '.code-keyword': token('Keyword'),
  '.code-builtin': token('Builtin'),
  '.code-function': token('Function'),
  '.code-constant': token('Constant'),
  '.code-number': token('Number'),
  '.code-string': token('String'),
  '.code-comment': token('Comment'),
  '.code-operator': token('Operator'),

  '.code-match': { background: 'rgb(66 150 250 / 0.16)', outline: `1px solid ${faint(35)}`, outlineOffset: '-1px' },
  '.code-bracket': { background: faint(10), outline: `1px solid ${faint(45)}`, outlineOffset: '-1px' },
  '.code-bracket-lone': {
    outline: '1px solid color-mix(in srgb, var(--kit-error) 80%, transparent)',
    outlineOffset: '-1px',
  },
  '.code-link, .code-link *': { textDecoration: 'underline', cursor: 'pointer' },

  '.error': { '--code-problem': 'var(--kit-error)' },
  '.warning': { '--code-problem': 'var(--ImGui_Warning_Text_Color)' },
  '.cm-line.code-marked': { background: 'color-mix(in srgb, var(--code-problem) 10%, transparent)' },
  '.code-marker': {
    textDecoration: 'underline wavy var(--code-problem) 1px',
    textDecorationSkipInk: 'none',
    textUnderlineOffset: '0.15em',
  },
  '.code-marker-end': { display: 'inline-block', width: '1ch', whiteSpace: 'pre' },
  // An empty box has no text to underline
  '.code-marker-end::before': { content: '"\\a0"' },

  '.cm-gutters': {
    border: 'none',
    background: 'linear-gradient(var(--ImGui_ChildBg) 0 0), var(--ImGui_MainBg)',
    color: 'var(--code-dim)',
    cursor: 'text',
  },
  '.cm-lineNumbers': { minWidth: 'calc(3ch + 1.5ch)' },
  '.cm-lineNumbers .cm-gutterElement': { minWidth: '0', padding: '0 0.75ch' },
  '.cm-gutterElement.code-marked': { color: 'var(--code-problem)' },
  '.cm-lineNumbers .cm-gutterElement.code-marked': { boxShadow: 'inset 0.15rem 0 var(--code-problem)' },
  '&.cm-focused .cm-gutterElement.code-caret-line:not(.code-marked)': { color: 'var(--kit-text)' },

  '.code-folds': { width: '1.8ch', cursor: 'default' },
  '.code-folds .cm-gutterElement': { display: 'flex', alignItems: 'center', justifyContent: 'center' },
  '.code-fold': {
    width: '0.6em',
    height: '0.6em',
    background: 'var(--code-dim)',
    clipPath: 'polygon(0 20%, 100% 20%, 50% 90%)',
    visibility: 'hidden',
  },
  '.cm-gutters:hover .code-fold': { visibility: 'visible' },
  '.cm-gutterElement:hover > .code-fold': { background: 'var(--kit-text)' },
  '.code-fold.closed': {
    background: 'var(--kit-text)',
    clipPath: 'polygon(20% 0, 90% 50%, 20% 100%)',
    visibility: 'visible',
  },
  '.code-dots': {
    margin: '0 1ch',
    padding: '0 0.5ch',
    background: 'var(--ImGui_Input_Background)',
    color: 'var(--code-dim)',
    cursor: 'pointer',
  },
  '.code-dots:hover': { background: 'var(--ImGui_Input_Background_Hover)' },
  '.code-dots[data-severity]': { outline: '1px solid var(--kit-error)', outlineOffset: '-1px' },
  '.code-dots[data-severity=warning]': { outlineColor: 'var(--ImGui_Warning_Text_Color)' },

  // Every space a dot and every tab an arrow. CodeMirror's own have fixed colours
  '.cm-highlightSpace': {
    background: `radial-gradient(circle at 50% 55%, ${faint(35)} 0.07rem, transparent 0.08rem) center / 1ch 100%`,
  },
  '.cm-highlightTab': { position: 'relative', background: 'none' },
  '.cm-highlightTab::before': {
    content: '""',
    position: 'absolute',
    inset: '50% 0.3ch auto 0.15ch',
    borderTop: `1px solid ${faint(35)}`,
    pointerEvents: 'none',
  },
  '.cm-highlightTab::after': {
    content: '""',
    position: 'absolute',
    right: '0.35ch',
    top: 'calc(50% - 0.18em)',
    width: '0.4em',
    height: '0.4em',
    border: `solid ${faint(35)}`,
    borderWidth: '1px 1px 0 0',
    transform: 'rotate(45deg)',
    pointerEvents: 'none',
  },
})

/** The row of every caret that has nothing selected. When the text doesn't have the keyboard, only that of the last one. */
export const currentRow = (alsoInactive: boolean) =>
  layer({
    above: false,
    class: 'code-rows',
    markers(view) {
      const { ranges, main } = view.state.selection
      const shown = view.hasFocus ? ranges : alsoInactive ? [main] : []
      const { scrollWidth } = view.scrollDOM
      const line = view.defaultLineHeight
      return shown.flatMap((range) =>
        !range.empty
          ? []
          : RectangleMarker.forRange(view, 'code-row', EditorSelection.cursor(range.head, range.assoc)).map(
              ({ top, height }) => new RectangleMarker('code-row', 0, top + (height - line) / 2, scrollWidth, line),
            ),
      )
    },
    update: (update) =>
      update.docChanged ||
      update.selectionSet ||
      update.focusChanged ||
      update.viewportChanged ||
      update.geometryChanged,
  })

class CaretLine extends GutterMarker {
  override elementClass = 'code-caret-line'
}
const caretLine = new CaretLine()

/** The numbers of the lines with a caret stand out. */
export const caretNumbers = gutterLineClass.compute(['doc', 'selection'], ({ doc, selection }) => {
  const builder = new RangeSetBuilder<GutterMarker>()
  let last = -1
  for (const { head } of [...selection.ranges].sort((a, b) => a.head - b.head)) {
    const { from } = doc.lineAt(head)
    if (from > last) builder.add(from, from, caretLine)
    last = Math.max(last, from)
  }
  return builder.finish()
})

/** At least three digits, so that the text doesn't move while a short one grows. */
export const lineNumber = (line: number, { doc }: EditorState) => String(line).padStart(digits(doc), '\u2007')
const digits = (doc: Text) => Math.max(3, String(doc.lines).length)
