/** Finding in a text, line by line, and what a match is replaced with (CodeSearch.cs). No DOM: a worker runs it too. */
import { classOf, foldCase } from './text'

export interface Query {
  text: string
  matchCase: boolean
  wholeWord: boolean
  regex: boolean
}

/** Every match in order, as offsets in the text. They don't overlap and are never empty. */
export interface Matches {
  from: ArrayLike<number>
  to: ArrayLike<number>
}

export const NO_MATCHES: Matches = { from: [], to: [] }

/** Not in the middle of a word on either side. A match that begins or ends with a sign is whole there. */
function isWhole(text: string, from: number, to: number): boolean {
  const word = (at: number) => at >= 0 && at < text.length && classOf(text[at]!) === 'word'
  return !(word(from - 1) && word(from)) && !(word(to) && word(to - 1))
}

export function findPlain(text: string, query: Query): Matches {
  const found = { from: [] as number[], to: [] as number[] }
  const fold = query.matchCase ? (what: string) => what : foldCase
  const wanted = fold(query.text)
  const where = fold(text)
  if (!wanted) return found
  for (let at = where.indexOf(wanted); at >= 0;) {
    const end = at + wanted.length
    const fits = !query.wholeWord || isWhole(text, at, end)
    if (fits) {
      found.from.push(at)
      found.to.push(end)
    }
    at = where.indexOf(wanted, fits ? end : at + 1)
  }
  return found
}

/**
 * Throws for what isn't an expression. JavaScript reads some that .NET knows as plain letters (`\A`, and `\p{L}` without its
 * Unicode mode); those are errors too, because they would find something else.
 */
export function compile({ text, matchCase }: Query): RegExp {
  const flags = matchCase ? 'g' : 'gi'
  try {
    return new RegExp(text, `${flags}u`)
  } catch (error) {
    if (unknownEscape(text)) throw error
    return new RegExp(text, flags)
  }
}

/** A letter after a backslash that means nothing in JavaScript. */
const unknownEscape = (text: string) =>
  [...text.matchAll(/\\([\s\S])/g)].some(([, char]) => /[A-Za-z]/.test(char!) && !/[bBdDwWsSfnrtvcxuk]/.test(char!))

/** The matches of an expression, and with a replacement what each becomes. */
export function findRegex(text: string, query: Query, replacement?: string): Matches & { replacements: string[] } {
  const regex = compile(query)
  const from: number[] = []
  const to: number[] = []
  const replacements: string[] = []
  let start = 0
  for (const line of text.split('\n')) {
    for (const match of line.matchAll(regex)) {
      const end = match.index + match[0].length
      if (!match[0] || (query.wholeWord && !isWhole(line, match.index, end))) continue
      from.push(start + match.index)
      to.push(start + end)
      if (replacement !== undefined) replacements.push(expand(replacement, match))
    }
    start += line.length + 1
  }
  return { from, to, replacements }
}

/** As `Match.Result` in .NET: `$1`, `${1}`, `${name}`, `$$`, `$&`, `$0` and so on. What names no group stays as it is. */
export function expand(replacement: string, match: RegExpExecArray): string {
  const end = match.index + match[0].length
  return replacement.replace(
    /\$(?:(\d+)|\{(\w+)\}|([$&`'+_]))/g,
    (whole, digits: string | undefined, name: string | undefined, sign: string | undefined) => {
      switch (sign) {
        case '$':
          return '$'
        case '&':
          return match[0]
        case '`':
          return match.input.slice(0, match.index)
        case "'":
          return match.input.slice(end)
        case '_':
          return match.input
        case '+':
          return match[match.length - 1] ?? ''
      }
      const group = digits ?? name!
      if (/^\d+$/.test(group)) return Number(group) < match.length ? (match[Number(group)] ?? '') : whole
      return match.groups && group in match.groups ? (match.groups[group] ?? '') : whole
    },
  )
}

/** The first match that starts at a place or after it. The number of all when there is none. */
export function firstFrom({ from }: Matches, at: number): number {
  let low = 0
  let high = from.length
  while (low < high) {
    const middle = (low + high) >> 1
    if (from[middle]! < at) low = middle + 1
    else high = middle
  }
  return low
}

/** The same, going on at the start of the text. -1 without matches. */
export function nextFrom(matches: Matches, at: number): number {
  const next = firstFrom(matches, at)
  if (next < matches.from.length) return next
  return matches.from.length ? 0 : -1
}

/** The last match that ends at a place or before it, going on at the end of the text. -1 without matches. */
export function lastBefore(matches: Matches, at: number): number {
  for (let index = firstFrom(matches, at) - 1; index >= 0; index--) if (matches.to[index]! <= at) return index
  return matches.from.length - 1
}

/** The match that is exactly this part of the text, or -1. */
export function indexOf(matches: Matches, from: number, to: number): number {
  const index = firstFrom(matches, from)
  return matches.from[index] === from && matches.to[index] === to ? index : -1
}
