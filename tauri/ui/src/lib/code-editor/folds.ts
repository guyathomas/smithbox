/** What is folded, and how that follows the text (CodeFolding.cs). Lines count from 0. */
import {
  EditorSelection,
  StateEffect,
  StateField,
  type EditorState,
  type SelectionRange,
  type Text,
} from '@codemirror/state'
import { Decoration, EditorView, gutter, GutterMarker, WidgetType, type Command } from '@codemirror/view'
import { t } from '$lib/kit'
import { FoldRanges } from './fold-ranges'
import { markersOf, worstIn } from './markers'
import { languageOf, lineChanges, type LineChange } from './tokens'

/** The lines that start a fold that is closed, each with the last line it hides. In order. */
type Closed = ReadonlyMap<number, number>

/** Asked for only when something is folded or the mouse is over the gutter, so they aren't worked out before. */
const ranges = StateField.define<() => FoldRanges>({
  create: lazy,
  update: (value, tr) =>
    tr.docChanged ||
    tr.startState.facet(languageOf) !== tr.state.facet(languageOf) ||
    tr.startState.tabSize !== tr.state.tabSize
      ? lazy(tr.state)
      : value,
})

function lazy(state: EditorState) {
  let made: FoldRanges | undefined
  return () => (made ??= new FoldRanges(state))
}

export const foldRanges = (state: EditorState) => state.field(ranges)()

/** Exactly these lines are folded, as far as they can be. */
const close = StateEffect.define<readonly number[]>()
/** The same by `FoldRanges.paths`, for a text that was written anew. */
export const closeByPath = StateEffect.define<ReadonlySet<string>>()

export const closed = StateField.define<Closed>({
  create: () => new Map(),
  update(value, tr) {
    const known = tr.startState.field(ranges) === tr.state.field(ranges)
    if (!value.size && !tr.effects.length) return value
    let next = value
    if (tr.docChanged && next.size) next = moved(next, lineChanges(tr.changes, tr.startState.doc, tr.newDoc))
    if (!known && next.size) next = checked(next, foldRanges(tr.state))
    for (const effect of tr.effects) {
      if (effect.is(close)) next = checked(new Map(effect.value.map((line) => [line, -1])), foldRanges(tr.state))
      else if (effect.is(closeByPath)) {
        const all = effect.value.size ? foldRanges(tr.state).paths() : []
        const lines = [...all].filter(({ path }) => effect.value.has(path)).map(({ line }) => [line, -1] as const)
        next = checked(new Map(lines), foldRanges(tr.state))
      }
    }
    // Whatever put a caret into hidden lines, it must be seen
    return next.size ? withoutCarets(next, tr.newDoc, tr.newSelection.ranges) : next
  },
})

/**
 * Folds follow an edit above them. Typing in the first line keeps the fold; when more than one line is replaced, those inside
 * are given up.
 */
export function moved(folds: Closed, changes: readonly LineChange[]): Closed {
  const place = (line: number, isHeader: boolean): number | null => {
    let shift = 0
    for (const { first, removed, inserted } of changes) {
      if (line < first) break
      if (line < first + removed) {
        if (isHeader && (line > first || removed > 1)) return null
        return first + shift + (isHeader ? 0 : inserted - 1)
      }
      shift += inserted - removed
    }
    return line + shift
  }
  const next = new Map<number, number>()
  for (const [header, end] of folds) {
    const line = place(header, true)
    if (line !== null) next.set(line, place(end, false)!)
  }
  return next
}

/** Without those that don't start a fold any more, and with new ends. */
function checked(folds: Closed, ranges: FoldRanges): Closed {
  const next = new Map<number, number>()
  for (const [header, before] of [...folds].sort(([a], [b]) => a - b)) {
    // The C# loses folds while a block isn't closed yet
    const end = ranges.unsure && before > header ? before : ranges.endOf(header)
    if (end !== null) next.set(header, end)
  }
  return next
}

function withoutCarets(folds: Closed, doc: Text, carets: readonly SelectionRange[]): Closed {
  let next: Map<number, number> | undefined
  for (const { head } of carets) {
    const line = doc.lineAt(head).number - 1
    for (const [header, end] of folds) {
      if (header < line && line <= end) (next ??= new Map(folds)).delete(header)
    }
  }
  return next ?? folds
}

/** The shown line above a hidden one. Null when it isn't hidden. */
function shownAbove(folds: Closed, line: number): number | null {
  for (const [header, end] of folds) if (header < line && line <= end) return header
  return null
}

/** The offsets a closed fold hides around this one: after the end of its first line to the end of its last. */
export function hiddenAround(state: EditorState, offset: number): { from: number; to: number } | null {
  const folds = state.field(closed, false)
  if (!folds?.size) return null
  const header = shownAbove(folds, state.doc.lineAt(offset).number - 1)
  if (header === null) return null
  return { from: state.doc.line(header + 1).to, to: state.doc.line(folds.get(header)! + 1).to }
}

/** The folds of the text, to find them again in another. */
export function closedPaths(state: EditorState): ReadonlySet<string> {
  const folds = state.field(closed, false)
  if (!folds?.size) return new Set()
  const all = [...foldRanges(state).paths()]
  return new Set(all.filter(({ line }) => folds.has(line)).map(({ path }) => path))
}

// --- Commands ---

function setClosed(view: EditorView, lines: readonly number[]) {
  const { state } = view
  const next = checked(new Map(lines.map((line) => [line, -1])), foldRanges(state))
  // A caret that would be hidden goes to the end of the line that stays
  let hid = false
  const carets = state.selection.ranges.map((range) => {
    const line = shownAbove(next, state.doc.lineAt(range.head).number - 1)
    if (line === null) return range
    hid = true
    return EditorSelection.cursor(state.doc.line(line + 1).to)
  })
  view.dispatch({
    effects: close.of(lines),
    selection: hid ? EditorSelection.create(carets, state.selection.mainIndex) : undefined,
    userEvent: 'fold',
  })
}

/** Closes the innermost fold that holds the line, or the next one around it that isn't closed yet. */
export function foldAt(view: EditorView, line: number): boolean {
  const folds = view.state.field(closed)
  const all = foldRanges(view.state)
  let header = all.headerFor(line)
  while (header !== null && folds.has(header)) header = all.around(header)
  if (header !== null) setClosed(view, [...folds.keys(), header])
  return true
}

/** Opens the fold of the line, or the innermost closed one that holds it. */
export function unfoldAt(view: EditorView, line: number): boolean {
  const folds = view.state.field(closed)
  const all = foldRanges(view.state)
  let header: number | null = folds.has(line) ? line : all.headerFor(line)
  while (header !== null && !folds.has(header)) header = all.around(header)
  if (header !== null) open(view, header)
  return true
}

const open = (view: EditorView, header: number) =>
  setClosed(
    view,
    [...view.state.field(closed).keys()].filter((line) => line !== header),
  )

export function foldAll(view: EditorView) {
  const all = foldRanges(view.state)
  setClosed(
    view,
    Array.from({ length: view.state.doc.lines }, (_, line) => line).filter((line) => all.canFold(line)),
  )
}

export const unfoldAll = (view: EditorView) => setClosed(view, [])

const caretLine = (view: EditorView) => view.state.doc.lineAt(view.state.selection.main.head).number - 1
export const foldHere: Command = (view) => foldAt(view, caretLine(view))
export const unfoldHere: Command = (view) => unfoldAt(view, caretLine(view))

// --- What is seen ---

/** Stands for the hidden lines. A frame shows that a marked line is among them. */
class Dots extends WidgetType {
  constructor(readonly severity: string | undefined) {
    super()
  }

  override eq(other: Dots) {
    return other.severity === this.severity
  }

  toDOM(view: EditorView) {
    const dots = document.createElement('span')
    dots.className = 'code-dots'
    if (this.severity) dots.dataset.severity = this.severity
    dots.textContent = '...'
    dots.role = 'button'
    dots.ariaLabel = t('CODE_Menu_Unfold')
    dots.addEventListener('mousedown', (event) => {
      if (event.button !== 0) return
      // The caret and the focus stay
      event.preventDefault()
      open(view, view.state.doc.lineAt(view.posAtDOM(dots)).number - 1)
    })
    return dots
  }
}

function hiddenLines(state: EditorState) {
  const { doc } = state
  const found = []
  let until = -1
  for (const [header, end] of state.field(closed)) {
    // Inside of one that is closed
    if (header <= until) continue
    until = end
    const from = doc.line(header + 1).to
    const to = doc.line(end + 1).to
    found.push(Decoration.replace({ widget: new Dots(worstIn(state, from + 1, to)) }).range(from, to))
  }
  return Decoration.set(found)
}

class Triangle extends GutterMarker {
  constructor(readonly closed: boolean) {
    super()
  }

  override eq(other: Triangle) {
    return other.closed === this.closed
  }

  override toDOM() {
    const triangle = document.createElement('span')
    triangle.className = this.closed ? 'code-fold closed' : 'code-fold'
    return triangle
  }
}
const isClosed = new Triangle(true)
const isOpen = new Triangle(false)

const lineOf = (view: EditorView, from: number) => view.state.doc.lineAt(from).number - 1

/** `elsewhere` gets a press beside a line that starts no fold. */
export const folding = (elsewhere: (view: EditorView, event: MouseEvent) => boolean) => [
  ranges,
  closed,
  EditorView.decorations.compute(['doc', closed, markersOf], hiddenLines),
  gutter({
    class: 'code-folds',
    lineMarker(view, { from }) {
      const line = lineOf(view, from)
      if (view.state.field(closed).has(line)) return isClosed
      return foldRanges(view.state).canFold(line) ? isOpen : null
    },
    lineMarkerChange: ({ state, startState }) =>
      state.field(closed) !== startState.field(closed) || state.field(ranges) !== startState.field(ranges),
    domEventHandlers: {
      mousedown(view, { from }, event) {
        const { button } = event as MouseEvent
        const line = lineOf(view, from)
        const folds = view.state.field(closed)
        const isFold = folds.has(line) || foldRanges(view.state).canFold(line)
        if (button !== 0 || !isFold) return elsewhere(view, event as MouseEvent)
        event.preventDefault()
        setClosed(view, folds.has(line) ? [...folds.keys()].filter((at) => at !== line) : [...folds.keys(), line])
        return true
      },
    },
  }),
]
