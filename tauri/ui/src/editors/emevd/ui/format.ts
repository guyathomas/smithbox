/** How blocks look (`EmevdFormat.cs`), and what is worked out from the rows of a script. */
import { t } from '$lib/kit'
import type { EmevdBlockKind, EmevdScriptView, EmevdViewLine, EmevdViewRow } from '../../../bindings/ed-emevd/ui'

/** Muted, so that white text is readable on them. */
const COLORS: Record<Exclude<EmevdBlockKind, 'Command'>, string> = {
  Condition: '#336bb3',
  Wait: '#b8851f',
  Skip: '#b3661a',
  Goto: '#b3661a',
  ControlFlow: '#b3661a',
  End: '#9e3838',
  Label: '#737373',
  Call: '#9e428c',
  Unknown: '#4d4d4d',
}
/** The banks from 2000 on take turns. */
const COMMANDS = ['#388c5c', '#5961b8', '#29858f', '#857a2e', '#7a4d9e', '#945c42', '#427599', '#668538']

export const blockColor = ({ kind, bank }: Pick<EmevdViewLine, 'kind' | 'bank'>): string =>
  kind === 'Command' ? COMMANDS[Math.abs(bank - 2000) % COMMANDS.length]! : COLORS[kind]

export const restName = (rest: EmevdScriptView['rest']): string =>
  rest === 'Unknown3' ? rest : t(`EMEVD_Rest_${rest}`)
export const RESTS = ['Default', 'Restart', 'End', 'Unknown3'] as const

/** In rem, with the gap under them. */
const HEIGHTS: Record<EmevdViewRow['kind'], number> = { Line: 1.75, Else: 1.75, Case: 1.75, Default: 1.5, End: 0.75 }
export const GAP = 0.15
/** Of the header of the event, which is over the rows. */
export const HAT = 3.6

/** Where each row begins below the header, and at last where they end. */
export function topsOf(rows: readonly EmevdViewRow[]): number[] {
  const tops = [0]
  for (const row of rows) tops.push(tops.at(-1)! + HEIGHTS[row.kind])
  return tops
}

/** The last row that begins at or before a place. */
export function rowAt(tops: readonly number[], y: number): number {
  let low = 0
  let high = Math.max(0, tops.length - 2)
  while (low < high) {
    const middle = Math.ceil((low + high) / 2)
    if (tops[middle]! <= y) low = middle
    else high = middle - 1
  }
  return low
}

export const isLine = (row: EmevdViewRow): boolean => row.kind !== 'End' && row.kind !== 'Default'

/** The row of each line. Those in collapsed blocks have the row of its head. */
export function rowsOfLines(script: EmevdScriptView): number[] {
  const rows: number[] = []
  let last = 0
  script.rows.forEach((row, index) => {
    if (isLine(row)) rows[row.line] = index
  })
  // The lines of a collapsed block come right after its head
  for (let line = 0; line < script.lines.length; line++) last = rows[line] ??= last
  return rows
}

/** The line that the row after or before a line shows. Undefined at the end, null for the header of the event. */
export function step(script: EmevdScriptView, from: number | null, down: boolean): number | null | undefined {
  const { rows } = script
  let at = from === null ? -1 : rowsOfLines(script)[from]!
  if (!down && from === null) return undefined
  for (at += down ? 1 : -1; at >= 0 && at < rows.length; at += down ? 1 : -1) {
    if (isLine(rows[at]!)) return rows[at]!.line
  }
  return down ? undefined : null
}

/** The line that heads the block around a line. */
export function headOf(script: EmevdScriptView, line: number): number | undefined {
  const at = rowsOfLines(script)[line]!
  for (let index = at - 1; index >= 0; index--) {
    const row = script.rows[index]!
    if (row.kind === 'Line' && row.endRow !== null && row.endRow > at) return row.line
  }
  return undefined
}

/** The next line that the search found, after the active one and round to the first. */
export function nextMatch(matches: readonly number[], active: number | null): number | undefined {
  return matches.find((line) => line > (active ?? -1)) ?? matches[0]
}

/** What was typed as a whole number, also as `0x1F`. */
export function wholeOf(text: string): number | undefined {
  const [, sign, digits] = /^\s*([+-]?)(0x[\da-f]+|\d+)\s*$/i.exec(text) ?? []
  if (digits === undefined) return undefined
  const value = Number(digits)
  return Number.isSafeInteger(value) ? (sign === '-' ? 0 - value : value) : undefined
}

/** Pairs of hex digits, with or without blanks. */
export function bytesOf(text: string): number[] | undefined {
  const digits = text.replace(/\s/g, '')
  if (digits.length % 2 || /[^\da-f]/i.test(digits)) return undefined
  return Array.from({ length: digits.length / 2 }, (_, at) => parseInt(digits.slice(at * 2, at * 2 + 2), 16))
}

/** The search of the properties, with `+`, `|` and `!`, as over the lists. */
export const isFound = (search: string, ...texts: (string | null | undefined)[]) => isMatch(search, false, texts)

/** `exact`: a term has to be the whole text. */
export function isMatch(search: string, exact: boolean, texts: (string | null | undefined)[]): boolean {
  if (!search.trim()) return true
  const all = texts.map((text) => (text ?? '').toLowerCase().trim())
  const has = (term: string) => {
    const isNot = term.startsWith('!')
    const wanted = (isNot ? term.slice(1) : term).trim()
    return all.some((text) => (exact ? text === wanted : text.includes(wanted))) !== isNot
  }
  return search
    .toLowerCase()
    .split('|')
    .some((terms) => terms.split('+').every((term) => has(term.trim())))
}
