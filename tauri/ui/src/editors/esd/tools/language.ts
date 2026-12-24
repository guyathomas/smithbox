import type { CompletionItem, Language, TextView, TokenKind } from '$lib/code-editor'

const KEYWORDS = 'def state if elif else always goto stop pass return while exit'.split(' ')
const words = new Set(KEYWORDS)
const completions: CompletionItem[] = [
  ...KEYWORDS.map((label): CompletionItem => ({ label, kind: 'keyword' })),
  { label: 'CallStatus', kind: 'builtin' },
  { label: 'CallDone', kind: 'builtin' },
]

/** The kinds of what a script is made of, each with how it starts. A space or another sign stands for nothing. */
const TOKEN =
  /(?<comment>#.*)|(?<string>"(?:\\.|[^"\\])*(?:"|\\?$))|(?<number>0[xX][0-9a-fA-F]*|(?=\.?[0-9])[0-9.]+(?:[eE][+-]?[0-9]*)?[fF]?)|(?<name>[\p{L}_][\p{L}\p{Nd}_]*)|(?<operator>[-+*/=!<>&|()[\],:.][=&|<>]*)/gu
/** Arguments of the machine, the values that a test keeps, and the state of a called machine. */
const BUILTIN = /^(?:CallStatus|CallDone|call|arg[0-9]+|r[0-7])$/
const CALL = /^[ \t]*\(/

/** The scripts of the Code window (`EsdScriptLanguage.cs`, crates/ed-esd/src/tools/code). No line depends on another. */
export const esd: Language = {
  name: 'ESD',
  lineComment: '#',
  completions,

  tokenize(line, _state, emit) {
    for (const { index, groups, 0: text } of line.matchAll(TOKEN)) {
      const end = index + text.length
      let kind: TokenKind | undefined
      if (groups!.name) {
        if (words.has(text)) kind = 'keyword'
        else if (BUILTIN.test(text)) kind = 'builtin'
        else if (CALL.test(line.slice(end))) kind = 'function'
      } else {
        kind = (['comment', 'string', 'number', 'operator'] as const).find((name) => groups![name] !== undefined)
      }
      if (kind) emit(index, end, kind)
    }
    return 0
  },
}

export const isMachine = (name: string) => /^(?:x|m|m_n)[0-9]+$/.test(name)

/** Where something is in a script: the machine by its name there, and the ID of the state. */
export interface Place {
  machine: string
  state: string | null
}

const machineOf = (line: string) => /^def[ \t]+([\p{L}\p{Nd}_]+)[ \t]*\(/u.exec(line)?.[1]
const stateOf = (line: string) => /^[ \t]+state(?:[ \t]+(-?[0-9]+))?[ \t]*:/.exec(line)

function indentOf(line: string): number {
  let indent = 0
  for (const letter of line) {
    if (letter === '\t') indent = (Math.floor(indent / 4) + 1) * 4
    else if (letter === ' ') indent++
    else break
  }
  return indent
}

/** The machine and the innermost state that a line is in, as the text is now. */
export function placeAt(doc: Pick<TextView, 'line'>, line: number): Place | undefined {
  let state: string | null | undefined
  /** What is around the line is indented less than all that comes after it. */
  let lowest = Infinity
  for (let at = line; at >= 0; at--) {
    const text = doc.line(at)
    if (/^[ \t]*(?:#|$)/.test(text)) continue
    const indent = indentOf(text)
    if (indent === 0) {
      const machine = machineOf(text)
      return machine === undefined ? undefined : { machine, state: state ?? null }
    }
    const found = state === undefined && indent < lowest ? stateOf(text) : null
    if (found) state = found[1] ?? null
    lowest = Math.min(lowest, indent)
  }
  return undefined
}

/** The line that a machine or state begins in, as the text is now. */
export function lineOf(doc: Pick<TextView, 'line' | 'lineCount'>, { machine, state }: Place): number | undefined {
  let isIn = false
  for (let at = 0; at < doc.lineCount; at++) {
    const text = doc.line(at)
    if (text.startsWith('def')) {
      if (isIn) return undefined
      isIn = machineOf(text) === machine
      if (isIn && state === null) return at
    } else if (isIn && stateOf(text)?.[1] === state) {
      return at
    }
  }
  return undefined
}

/** The state that the number of a `goto` stands for. */
export function gotoAt(line: string, column: number, number: string): string | undefined {
  const sign = /(?:^|[^\p{L}\p{Nd}_])goto[ \t]+(-?)$/u.exec(line.slice(0, column))?.[1]
  return sign === undefined || !/^[0-9]+$/.test(number) ? undefined : String(BigInt(sign + number))
}
