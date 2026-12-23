/** Rules about characters and lines, as the C# has them in CodeText.cs. All columns count UTF-16 units. */
import type { Line, Text } from '@codemirror/state'
import type { Pos, TextView } from './types'

const LETTER = /\p{L}/u
const DIGIT = /\p{Nd}/u
const SPACE = /[^\S\uFEFF]|\x85/

/** One UTF-16 unit each, like `char.IsLetter` and its kind. */
export const isLetter = (char: string) => LETTER.test(char)
export const isDigit = (char: string) => DIGIT.test(char)
export const isLetterOrDigit = (char: string) => LETTER.test(char) || DIGIT.test(char)
/** What a name is made of. */
export const isNameChar = (char: string) => char === '_' || isLetterOrDigit(char)

export type CharClass = 'space' | 'word' | 'symbol'

export function classOf(char: string): CharClass {
  const code = char.charCodeAt(0)
  // Most text is ASCII
  if (code < 0x80) {
    if (code === 0x20 || (code >= 9 && code <= 13)) return 'space'
    const word = (code >= 48 && code <= 57) || (code >= 65 && code <= 90) || (code >= 97 && code <= 122) || code === 95
    return word ? 'word' : 'symbol'
  }
  if (SPACE.test(char)) return 'space'
  // Half of a character outside the first plane is part of a word
  return (code >= 0xd800 && code <= 0xdfff) || isLetterOrDigit(char) ? 'word' : 'symbol'
}

/** The run of one class around a column. At the end of the line the character before it decides. */
export function runAt(line: string, column: number): { start: number; end: number } {
  if (!line) return { start: 0, end: 0 }
  let start = Math.min(column, line.length - 1)
  let end = start + 1
  const kind = classOf(line[start]!)
  while (start > 0 && classOf(line[start - 1]!) === kind) start--
  while (end < line.length && classOf(line[end]!) === kind) end++
  return { start, end }
}

/** Where Ctrl+Left goes: over white space, then over one run. */
export function wordLeft(line: string, column: number): number {
  let at = column
  while (at > 0 && classOf(line[at - 1]!) === 'space') at--
  return at > 0 ? runAt(line.slice(0, at), at).start : 0
}

/** Where Ctrl+Right goes: over white space, then to the end of one run. */
export function wordRight(line: string, column: number): number {
  let at = column
  while (at < line.length && classOf(line[at]!) === 'space') at++
  return at < line.length ? runAt(line, at).end : at
}

/** The spaces and tabs a line begins with. */
export const indentOf = (line: string) => /^[ \t]*/.exec(line)![0]

/** The column on the screen, with tabs to the next stop. A pair of surrogates is one. */
export function screenColumn(line: string, column: number, tabSize: number): number {
  let at = 0
  for (const char of line.slice(0, column)) at += char === '\t' ? tabSize - (at % tabSize) : 1
  return at
}

/** The first line break decides for the whole text. */
export const lineEnding = (text: string) => /\r\n?|\n/.exec(text)?.[0] ?? '\n'

/**
 * For comparing without case. Each unit by itself, as in `OrdinalIgnoreCase`, so that every position stays what it is.
 */
export function foldCase(text: string): string {
  const upper = text.toUpperCase()
  if (upper.length === text.length) return upper
  return Array.from({ length: text.length }, (_, at) => {
    const one = text[at]!.toUpperCase()
    return one.length === 1 ? one : text[at]!
  }).join('')
}

export const viewOf = (text: Text): TextView => ({
  lineCount: text.lines,
  line: (index) => text.line(index + 1).text,
  toString: () => text.toString(),
})

export function posAt(text: Text, offset: number): Pos {
  const line = text.lineAt(offset)
  return { line: line.number - 1, column: offset - line.from }
}

/** The offset of a place, or the nearest that exists. */
export const offsetAt = (text: Text, { line, column }: Pos): number =>
  offsetIn(text.line(clamp(line + 1, 1, text.lines)), column)

/** The offset of a column, or the nearest that the line has. Never between the two halves of a character. */
export function offsetIn({ from, length, text }: Line, column: number): number {
  const at = clamp(column, 0, length)
  return from + (/[\ud800-\udbff][\udc00-\udfff]/.test(text.slice(Math.max(0, at - 1), at + 1)) ? at - 1 : at)
}

export const clamp = (value: number, least: number, most: number) => Math.max(least, Math.min(value, most))
