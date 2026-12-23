/** The tokens of the whole text, for everything that has to know what a character is part of. */
import { Facet, RangeSetBuilder, StateField, type ChangeDesc, type Text } from '@codemirror/state'
import { Decoration, ViewPlugin, type DecorationSet, type EditorView, type ViewUpdate } from '@codemirror/view'
import type { Language, Token, TokenKind } from './types'

/** Lines of the text before an edit, and what took their place. */
export interface LineChange {
  /** The first one, from 0, before the edit. */
  first: number
  removed: number
  inserted: number
}

/** The lines an edit touched, in order. Changes on one line are one. */
export function lineChanges(changes: ChangeDesc, before: Text, after: Text): LineChange[] {
  const found: (LineChange & { now: number })[] = []
  changes.iterChangedRanges((fromA, toA, fromB, toB) => {
    const first = before.lineAt(fromA).number - 1
    const last = before.lineAt(toA).number - 1
    const now = after.lineAt(fromB).number - 1
    const lastNow = after.lineAt(toB).number - 1
    const top = found.at(-1)
    if (top && first < top.first + top.removed) {
      top.removed = last - top.first + 1
      top.inserted = lastNow - top.now + 1
    } else found.push({ first, removed: last - first + 1, now, inserted: lastNow - now + 1 })
  })
  return found.map(({ first, removed, inserted }) => ({ first, removed, inserted }))
}

interface Line {
  tokens: readonly Token[]
  start: number
  end: number
}

const NONE: readonly Token[] = []

/**
 * Worked out down to the line somebody asks for, and kept. After an edit, only what it changed is read again, and the lines
 * below it until the state they start with is the same as before.
 */
export class Tokens {
  /** Lines before this one are right. */
  private known = 0
  private lines: (Line | undefined)[] = []

  constructor(
    readonly language: Language | null,
    private readonly text: Text,
  ) {}

  /** From 0. */
  of(line: number): readonly Token[] {
    this.read(line)
    return this.lines[line]?.tokens ?? NONE
  }

  /** The state a line starts with. */
  startOf(line: number): number {
    this.read(line - 1)
    return this.lines[line - 1]?.end ?? 0
  }

  at(line: number, column: number): Token | undefined {
    const tokens = this.of(line)
    let from = 0
    let to = tokens.length
    while (from < to) {
      const middle = (from + to) >> 1
      if (tokens[middle]!.end <= column) from = middle + 1
      else to = middle
    }
    const token = tokens[from]
    return token && token.start <= column ? token : undefined
  }

  /** Not part of a string or a comment. */
  isCode(line: number, column: number): boolean {
    const kind = this.at(line, column)?.kind
    return kind !== 'string' && kind !== 'comment'
  }

  after(changes: ChangeDesc, text: Text): Tokens {
    const next = new Tokens(this.language, text)
    if (!this.language) return next
    next.known = this.known
    let copied = 0
    for (const { first, removed, inserted } of lineChanges(changes, this.text, text)) {
      for (; copied < first && copied < this.lines.length; copied++) next.lines.push(this.lines[copied])
      if (first < this.lines.length) next.lines.length += inserted
      next.known = Math.min(next.known, first)
      copied = first + removed
    }
    for (; copied < this.lines.length; copied++) next.lines.push(this.lines[copied])
    return next
  }

  private read(to: number) {
    const { language, text, lines } = this
    if (!language) return
    const last = Math.min(to, text.lines - 1)
    for (; this.known <= last; this.known++) {
      const start = this.known ? lines[this.known - 1]!.end : 0
      if (lines[this.known]?.start === start) continue
      const tokens: Token[] = []
      const line = text.line(this.known + 1).text
      const end = language.tokenize(line, start, (from, to, kind) => tokens.push({ start: from, end: to, kind }))
      lines[this.known] = { tokens, start, end }
    }
  }
}

export const languageOf = Facet.define<Language | null, Language | null>({ combine: (values) => values[0] ?? null })

export const tokensOf = StateField.define<Tokens>({
  create: (state) => new Tokens(state.facet(languageOf), state.doc),
  update(tokens, tr) {
    const language = tr.state.facet(languageOf)
    if (language !== tokens.language) return new Tokens(language, tr.newDoc)
    return tr.docChanged ? tokens.after(tr.changes, tr.newDoc) : tokens
  },
})

const marks = Object.fromEntries(
  (['keyword', 'builtin', 'function', 'constant', 'number', 'string', 'comment', 'operator'] as const).map((kind) => [
    kind,
    Decoration.mark({ class: `code-${kind}` }),
  ]),
) as Partial<Record<TokenKind, Decoration>>

/** Calls it for every token in sight, in order. */
export function eachVisibleToken(view: EditorView, found: (from: number, to: number, kind: TokenKind) => void) {
  const { doc } = view.state
  const tokens = view.state.field(tokensOf)
  let done = -1
  for (const { from, to } of view.visibleRanges) {
    for (let at = from; at <= to;) {
      const line = doc.lineAt(at)
      for (const token of tokens.of(line.number - 1)) {
        const start = line.from + token.start
        const end = line.from + token.end
        // A long line may be shown in parts
        if (start <= done || end < from || start > to) continue
        done = start
        found(start, end, token.kind)
      }
      at = line.to + 1
    }
  }
}

function colours(view: EditorView): DecorationSet {
  const builder = new RangeSetBuilder<Decoration>()
  eachVisibleToken(view, (from, to, kind) => {
    const mark = marks[kind]
    if (mark) builder.add(from, to, mark)
  })
  return builder.finish()
}

const tokensChanged = (update: ViewUpdate) => update.startState.field(tokensOf) !== update.state.field(tokensOf)

/** Colours for the text in sight, by `languageOf`. */
export const highlighting = [
  tokensOf,
  ViewPlugin.fromClass(
    class {
      decorations: DecorationSet
      constructor(view: EditorView) {
        this.decorations = colours(view)
      }
      update(update: ViewUpdate) {
        if (update.viewportChanged || tokensChanged(update)) this.decorations = colours(update.view)
      }
    },
    { decorations: (plugin) => plugin.decorations },
  ),
]
