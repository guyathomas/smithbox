/** Problems shown in the text: a line under them, the line washed in their colour, and a bar beside the numbers. */
import { RangeSet, RangeSetBuilder, StateEffect, StateField, type EditorState, type Text } from '@codemirror/state'
import { Decoration, EditorView, GutterMarker, gutterLineClass, WidgetType } from '@codemirror/view'
import { classOf, clamp } from './text'
import type { CodeMarker } from './types'

export type Severity = CodeMarker['severity']

/** With offsets, so that it moves with what is typed. */
export interface PlacedMarker {
  from: number
  to: number
  severity: Severity
  message: string
}

/** Where a marker stands in a text. An empty one marks the word there, or one character if there is none. */
export function placed(doc: Text, { line, column, endColumn, severity, message }: CodeMarker): PlacedMarker {
  const at = doc.line(clamp(line + 1, 1, doc.lines))
  const start = clamp(column, 0, at.length)
  let end = clamp(endColumn ?? 0, 0, at.length)
  if (end <= start) {
    end = start
    while (end < at.length && classOf(at.text[end]!) === 'word') end++
    if (end === start && end < at.length) end++
  }
  return { from: at.from + start, to: at.from + end, severity, message }
}

export const setMarkers = StateEffect.define<readonly PlacedMarker[]>()

export const markersOf = StateField.define<readonly PlacedMarker[]>({
  create: () => [],
  update(value, tr) {
    let next = value
    if (tr.docChanged && next.length) {
      next = next.map((marker) => {
        const from = tr.changes.mapPos(marker.from, 1)
        return { ...marker, from, to: Math.max(from, tr.changes.mapPos(marker.to, -1)) }
      })
    }
    for (const effect of tr.effects) if (effect.is(setMarkers)) next = effect.value
    return next
  },
})

const worse = (a: Severity | undefined, b: Severity): Severity => (a === 'error' ? a : b)

/** The worst that begins in this part of the text. */
export function worstIn(state: EditorState, from: number, to: number): Severity | undefined {
  let worst: Severity | undefined
  for (const marker of state.field(markersOf)) {
    if (marker.from >= from && marker.from <= to) worst = worse(worst, marker.severity)
  }
  return worst
}

/** What is there to mark when the text has ended. */
class Nothing extends WidgetType {
  constructor(readonly severity: Severity) {
    super()
  }

  override eq(other: Nothing) {
    return other.severity === this.severity
  }

  toDOM() {
    const space = document.createElement('span')
    space.className = `code-marker code-marker-end ${this.severity}`
    return space
  }
}

const decorations = EditorView.decorations.compute(['doc', markersOf], (state) => {
  const found = []
  const lines = worstOfLines(state)
  for (const [from, severity] of lines) found.push(Decoration.line({ class: `code-marked ${severity}` }).range(from))
  for (const { from, to, severity } of state.field(markersOf)) {
    found.push(
      from === to
        ? Decoration.widget({ widget: new Nothing(severity), side: 1 }).range(from)
        : Decoration.mark({ class: `code-marker ${severity}` }).range(from, to),
    )
  }
  return Decoration.set(found, true)
})

class Bar extends GutterMarker {
  constructor(severity: Severity) {
    super()
    this.elementClass = `code-marked ${severity}`
  }
}
const bars = { error: new Bar('error'), warning: new Bar('warning') }

const beside = gutterLineClass.compute(['doc', markersOf], (state): RangeSet<GutterMarker> => {
  const builder = new RangeSetBuilder<GutterMarker>()
  for (const [from, severity] of [...worstOfLines(state)].sort(([a], [b]) => a - b)) {
    builder.add(from, from, bars[severity])
  }
  return builder.finish()
})

/** By the offset where the line starts. */
function worstOfLines(state: EditorState): Map<number, Severity> {
  const lines = new Map<number, Severity>()
  for (const { from, severity } of state.field(markersOf)) {
    const line = state.doc.lineAt(from).from
    lines.set(line, worse(lines.get(line), severity))
  }
  return lines
}

export const markers = [markersOf, decorations, beside]
