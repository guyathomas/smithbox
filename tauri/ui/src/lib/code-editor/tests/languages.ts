/** The languages of the event and talk scripts, as their editors will bring them: they show that `Language` serves them. */
import type { CompletionItem, Language, TokenKind } from '../types'

const items = (kind: CompletionItem['kind'], labels: string[]) => labels.map((label) => ({ label, kind }))

const NUMBER = /0[xX][0-9a-fA-F]*|[0-9.]+(?:[eE][+-]?[0-9]*)?[fF]?/y
const WORD = /[\p{L}_][\p{L}\p{Nd}_]*/uy
const CALL = /[ \t]*\(/y

/** What both have in common. `kind` tells what a name is, unless a `(` makes it a call. */
function scripted(
  string: RegExp,
  operator: RegExp,
  kind: (word: string) => TokenKind | undefined,
  other?: (line: string, at: number) => TokenKind | undefined,
): Language['tokenize'] {
  return (line, _state, emit) => {
    const ends = (pattern: RegExp, at: number) => {
      pattern.lastIndex = at
      return pattern.test(line) ? pattern.lastIndex : -1
    }
    for (let at = 0; at < line.length;) {
      const start = at
      const char = line[at]!
      if (char === '#') {
        emit(at, line.length, 'comment')
        break
      } else if (char === '"') emit(start, (at = ends(string, at)), 'string')
      else if (/[0-9]/.test(char) || (char === '.' && /[0-9]/.test(line[at + 1] ?? ''))) {
        emit(start, (at = ends(NUMBER, at)), 'number')
      } else if ((at = ends(WORD, start)) >= 0) {
        const found = kind(line.slice(start, at)) ?? (ends(CALL, at) >= 0 ? 'function' : other?.(line, start))
        if (found) emit(start, at, found)
      } else if ((at = ends(operator, start)) >= 0) emit(start, at, 'operator')
      else at = start + 1
    }
    return 0
  }
}

const eventWords = 'event else switch default case pass break layer raw restart end'.split(' ')

export const emevd: Language = {
  name: 'EMEVD',
  lineComment: '#',
  completions: items('keyword', eventWords),
  tokenize: scripted(
    /"[^"]*"?/y,
    /[-=(),:@]/y,
    (word) => (eventWords.includes(word) ? 'keyword' : /^X\d+_[1-9]\d*$/.test(word) ? 'builtin' : undefined),
    // The name of a value inside the brackets of an instruction
    (line, at) => {
      const before = line.slice(0, at)
      return before.split('(').length > before.split(')').length ? 'constant' : undefined
    },
  ),
}

const talkWords = 'def state if elif else always goto stop pass return while exit'.split(' ')

export const esd: Language = {
  name: 'ESD',
  lineComment: '#',
  completions: [...items('keyword', talkWords), ...items('builtin', ['CallStatus', 'CallDone'])],
  tokenize: scripted(/"(?:\\.|[^"\\])*(?:"|\\?$)/y, /[-+*/=!<>&|()[\],:.][=&|<>]*/y, (word) =>
    talkWords.includes(word)
      ? 'keyword'
      : /^(?:CallStatus|CallDone|call|arg[0-9]+|r[0-7])$/.test(word)
        ? 'builtin'
        : undefined,
  ),
}
