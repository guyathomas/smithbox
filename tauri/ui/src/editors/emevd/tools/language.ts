import type { CompletionItem, Language, TokenKind } from '$lib/code-editor'

const KEYWORDS = 'event else switch default case pass break layer raw restart end'.split(' ')
const words = new Set(KEYWORDS)
const completions: CompletionItem[] = KEYWORDS.map((label) => ({ label, kind: 'keyword' }))

/** The kinds of what a script is made of, each with how it starts. A space or another sign stands for nothing. */
const TOKEN =
  /(?<comment>#.*)|(?<string>"[^"]*"?)|(?<number>0[xX][0-9a-fA-F]*|(?=\.?[0-9])[0-9.]+(?:[eE][+-]?[0-9]*)?[fF]?)|(?<name>[\p{L}_][\p{L}\p{Nd}_]*)|(?<operator>[-=(),:@])/gu
/** A parameter of the event: `X<source>_<size>` */
const SLOT = /^X[0-9]+_[0-9]+$/
const CALL = /^[ \t]*\(/

/** The scripts of the Code window (`EmevdCodeLanguage.cs`, crates/ed-emevd/src/tools/code). No line depends on another. */
export const emevd: Language = {
  name: 'EMEVD',
  lineComment: '#',
  completions,

  tokenize(line, _state, emit) {
    /** How many brackets are open. A word in them is the name of a value. */
    let depth = 0
    for (const { index, groups, 0: text } of line.matchAll(TOKEN)) {
      const end = index + text.length
      let kind: TokenKind | undefined
      if (groups!.name) {
        if (words.has(text)) kind = 'keyword'
        else if (SLOT.test(text)) kind = 'builtin'
        else if (CALL.test(line.slice(end))) kind = 'function'
        else if (depth > 0) kind = 'constant'
      } else {
        kind = (['comment', 'string', 'number', 'operator'] as const).find((name) => groups![name] !== undefined)
        if (text === '(') depth++
        else if (text === ')') depth--
      }
      if (kind) emit(index, end, kind)
    }
    return 0
  },
}

/** The ID in the header of the event that a line is in, as the text is now. */
export function eventAt(doc: { line(index: number): string }, line: number): number | undefined {
  for (let at = line; at >= 0; at--) {
    const text = doc.line(at)
    if (!text.startsWith('event ')) continue
    const id = /^event[ \t]+(-?[0-9]+)[ \t]*(?::|[ \t]|$)/.exec(text)?.[1]
    return id === undefined ? undefined : Number(id)
  }
  return undefined
}

/** The instruction that a column is an argument of, by its name in the script, and which argument that is. */
export function argumentAt(line: string, column: number): { name: string; index: number } | undefined {
  const open = line.indexOf('(')
  if (open < 0 || column <= open) return undefined
  const name = line
    .slice(0, open)
    .trim()
    .replace(/^else\s+/, '')
  let index = 0
  let isQuoted = false
  for (const letter of line.slice(open + 1, column)) {
    if (letter === '"') isQuoted = !isQuoted
    else if (letter === ',' && !isQuoted) index++
  }
  return { name, index }
}
