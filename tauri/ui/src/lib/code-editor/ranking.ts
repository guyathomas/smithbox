/** What a list of suggestions is made of and how it is ordered (CodeCompletion.cs). */
import type { EditorState } from '@codemirror/state'
import { foldCase, isDigit, isNameChar, posAt, viewOf } from './text'
import { tokensOf } from './tokens'
import type { CompletionContext, CompletionItem, CompletionKind } from './types'

/** The most that is shown. */
export const MOST = 200

export function contextAt(state: EditorState, offset: number, forced: boolean): CompletionContext {
  const caret = posAt(state.doc, offset)
  const text = state.doc.lineAt(offset).text
  let start = caret.column
  while (start > 0 && isNameChar(text[start - 1]!)) start--
  let end = caret.column
  while (end < text.length && isNameChar(text[end]!)) end++
  return {
    doc: viewOf(state.doc),
    caret,
    prefix: text.slice(start, caret.column),
    start,
    end,
    ...memberAt(text, start),
    ...insideOf(state, caret.line, text.slice(0, caret.column)),
    forced,
  }
}

/** The `.` or `:` before a word, and the name before that. Not the `..` of Lua, and not the point in `1.5`. */
export function memberAt(text: string, start: number): Pick<CompletionContext, 'separator' | 'receiver'> {
  const none = { separator: null, receiver: null }
  const separator = text[start - 1]
  if ((separator !== '.' && separator !== ':') || (separator === '.' && text[start - 2] === '.')) return none
  let from = start - 1
  while (from > 0 && isNameChar(text[from - 1]!)) from--
  const receiver = text.slice(from, start - 1)
  if (receiver && isDigit(receiver[0]!)) return none
  return { separator, receiver: receiver || null }
}

/** By asking the language what a letter would be that is typed here. So it knows by itself whether a string has ended. */
function insideOf(state: EditorState, line: number, before: string) {
  const tokens = state.field(tokensOf)
  let kind
  tokens.language?.tokenize(`${before}x`, tokens.startOf(line), (_start, end, token) => {
    if (end > before.length) kind = token
  })
  return { inString: kind === 'string', inComment: kind === 'comment' }
}

const isUpper = (char: string) => /\p{Lu}/u.test(char)
const isLower = (char: string) => /\p{Ll}/u.test(char)

/** Where the parts of a name start: `Get|Dist`, `TARGET|ENE|0`, `HTTP|Server`. */
export function partStarts(name: string): number[] {
  const starts: number[] = []
  for (let at = 0; at < name.length; at++) {
    const char = name[at]!
    const before = name[at - 1]
    if (char === '_') continue
    if (before === undefined || before === '_') starts.push(at)
    else if (isDigit(char)) {
      if (!isDigit(before)) starts.push(at)
    } else if (isUpper(char)) {
      const next = name[at + 1]
      if (isLower(before) || isDigit(before) || (isUpper(before) && next && isLower(next))) starts.push(at)
    }
  }
  return starts
}

/**
 * How well a name fits what was typed; less is better. 0: starts with it. 1: the same, but for the case. 2: a part of it does, or
 * the parts start with its letters (`gd` for `GetDist`). 3: contains it. Null: doesn't fit.
 */
export function score(name: string, typed: string): 0 | 1 | 2 | 3 | null {
  if (name.startsWith(typed)) return 0
  const upper = foldCase(name)
  const wanted = foldCase(typed)
  if (upper.startsWith(wanted)) return 1
  const contains = upper.includes(wanted)
  if (!contains && typed.length < 2) return null
  const parts = partStarts(name)
  if (contains && parts.some((at) => upper.startsWith(wanted, at))) return 2
  if (typed.length >= 2) {
    let found = 0
    for (const at of parts) if (upper[at] === wanted[found]) found++
    if (found === wanted.length) return 2
  }
  return contains ? 3 : null
}

const KINDS: CompletionKind[] = ['method', 'function', 'constant', 'variable', 'keyword', 'builtin', 'word']

/** Those that fit, the best first. Of items with the same label the first one given counts. */
export function rank(items: Iterable<CompletionItem>, typed: string): CompletionItem[] {
  const seen = new Set<string>()
  const found: { item: CompletionItem; score: number; kind: number }[] = []
  for (const item of items) {
    if (!item.label || seen.has(item.label)) continue
    seen.add(item.label)
    const fits = score(item.label, typed)
    if (fits !== null) found.push({ item, score: fits, kind: KINDS.indexOf(item.kind) })
  }
  found.sort(
    (a, b) =>
      a.score - b.score ||
      a.kind - b.kind ||
      a.item.label.length - b.item.label.length ||
      byName(foldCase(a.item.label), foldCase(b.item.label)),
  )
  return found.slice(0, MOST).map(({ item }) => item)
}

const byName = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0)
