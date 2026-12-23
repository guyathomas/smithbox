import type { CompletionItem, Language, TextView, Token, TokenKind } from './types'

const KEYWORDS =
  'and break do else elseif end false for function if in local nil not or repeat return then true until while'.split(
    ' ',
  )
const BUILTINS = (
  'self _G _VERSION ' +
  'assert collectgarbage dofile error getfenv getmetatable ipairs load loadfile loadstring module next pairs pcall print ' +
  'rawequal rawget rawset require select setfenv setmetatable tonumber tostring type unpack xpcall ' +
  'coroutine debug io math os package string table'
).split(' ')

const words = new Map<string, TokenKind>([
  ...KEYWORDS.map((word) => [word, 'keyword'] as const),
  ...BUILTINS.map((word) => [word, 'builtin'] as const),
])

const completions: CompletionItem[] = [
  ...KEYWORDS.map((label) => ({ label, kind: 'keyword' as const })),
  ...BUILTINS.map((label) => ({ label, kind: 'builtin' as const })),
]

const SPACE = /\s/
const NAME = /[A-Za-z_][A-Za-z0-9_]*/y
/** Any number of dots, as Lua 5.1 itself reads a number. The exponent counts only with a digit in it. */
const NUMBER = /0[xX][0-9a-fA-F.]*(?:[pP][+-]?[0-9]+)?|[0-9.]+(?:[eE][+-]?[0-9]+)?/y
const LONG_OPEN = /\[=*\[/y
const CALL = /[ \t]*\(/y
const CONSTANT = /^(?=.*[A-Z])[A-Z0-9_]{2,}$/
const OPERATOR = /[-+*/%^#=~<>(){}[\];:,.&|!]/
const DIGIT = /[0-9]/

/** Where a match at this place ends, or -1. */
function matchEnd(pattern: RegExp, line: string, at: number): number {
  pattern.lastIndex = at
  return pattern.test(line) ? pattern.lastIndex : -1
}

/** After the `]==]` with this many `=`, or -1. */
function longClose(line: string, from: number, level: number): number {
  const close = `]${'='.repeat(level)}]`
  const at = line.indexOf(close, from)
  return at < 0 ? -1 : at + close.length
}

/** After the closing quote. A string that isn't closed ends with its line. */
function stringEnd(line: string, start: number): number {
  for (let at = start + 1; at < line.length; at++) {
    if (line[at] === '\\') at++
    else if (line[at] === line[start]) return at + 1
  }
  return line.length
}

/** A symbol that starts a comment, a long string or a number instead. In `..5` the number is the 5. */
const startsToken = (line: string, at: number) =>
  line.startsWith('--', at) ||
  matchEnd(LONG_OPEN, line, at) >= 0 ||
  (line[at] === '.' && DIGIT.test(line[at + 1] ?? '') && line[at - 1] !== '.')

/**
 * Lua 5.1, as in the game's AI scripts and in Havok Script. The state is 0, or n in a long string `[==[` with n - 1 `=`, or
 * -n in such a comment.
 */
export const lua: Language = {
  name: 'Lua',
  lineComment: '--',
  completions,

  tokenize(line, state, emit) {
    let at = 0
    /** A long string or comment from its start to its end. Returns the state after it. */
    const long = (start: number, from: number, level: number, kind: 'string' | 'comment') => {
      const end = longClose(line, from, level)
      at = end < 0 ? line.length : end
      if (at > start) emit(start, at, kind)
      return end < 0 ? (kind === 'string' ? level + 1 : -level - 1) : 0
    }

    if (state !== 0) state = long(0, 0, Math.abs(state) - 1, state < 0 ? 'comment' : 'string')
    while (at < line.length) {
      const start = at
      const char = line[at]!
      if (SPACE.test(char)) {
        at++
      } else if (line.startsWith('--', at)) {
        const open = matchEnd(LONG_OPEN, line, at + 2)
        if (open < 0) {
          emit(start, line.length, 'comment')
          return 0
        }
        state = long(start, open, open - at - 4, 'comment')
      } else if (char === '[' && matchEnd(LONG_OPEN, line, at) >= 0) {
        const open = LONG_OPEN.lastIndex
        state = long(start, open, open - at - 2, 'string')
      } else if (char === '"' || char === "'") {
        at = stringEnd(line, start)
        emit(start, at, 'string')
      } else if (DIGIT.test(char) || (char === '.' && DIGIT.test(line[at + 1] ?? ''))) {
        at = matchEnd(NUMBER, line, at)
        emit(start, at, 'number')
      } else if ((at = matchEnd(NAME, line, start)) >= 0) {
        const name = line.slice(start, at)
        const kind =
          words.get(name) ?? (matchEnd(CALL, line, at) >= 0 ? 'function' : CONSTANT.test(name) ? 'constant' : undefined)
        if (kind) emit(start, at, kind)
      } else {
        at = start + 1
        // Any other letter or sign keeps the colour of the text
        if (!OPERATOR.test(char)) continue
        while (at < line.length && OPERATOR.test(line[at]!) && !startsToken(line, at)) at++
        emit(start, at, 'operator')
      }
    }
    return state
  },

  folds: blocks,
}

const CLOSED_BY_END = new Set(['function', 'if', 'for', 'while', 'do'])

/**
 * Folds by blocks: what opens one to the line before its end, which stays shown. An `if` folds in parts. Null when the
 * blocks don't balance.
 */
function blocks(doc: TextView, tokens: (line: number) => readonly Token[]): Map<number, number> | null {
  const regions = new Map<number, number>()
  const open: { kind: string; line: number; beforeDo?: boolean }[] = []

  const add = (header: number, last: number) => {
    if (last > header && last > (regions.get(header) ?? -1)) regions.set(header, last)
  }
  const close = (line: number, closes: (kind: string) => boolean) => {
    const top = open.at(-1)
    if (!top || !closes(top.kind)) return false
    add(top.line, line - 1)
    open.pop()
    return true
  }

  for (let line = 0; line < doc.lineCount; line++) {
    let text: string | undefined
    for (const token of tokens(line)) {
      if (token.kind !== 'keyword' && token.kind !== 'operator') continue
      text ??= doc.line(line)
      const word = text.slice(token.start, token.end)
      if (token.kind === 'operator') {
        for (const char of word) {
          if (char === '{') open.push({ kind: '{', line })
          else if (char === '}' && !close(line, (kind) => kind === '{')) return null
        }
        continue
      }
      switch (word) {
        case 'function':
        case 'if':
        case 'repeat':
          open.push({ kind: word, line })
          break
        case 'for':
        case 'while':
          open.push({ kind: word, line, beforeDo: true })
          break
        case 'do': {
          // That of a loop opens nothing more. The C# counts loops, so a block in the head of a loop confuses it
          const top = open.at(-1)
          if (top?.beforeDo) top.beforeDo = false
          else open.push({ kind: word, line })
          break
        }
        case 'else':
        case 'elseif': {
          const top = open.at(-1)
          if (top?.kind !== 'if') return null
          add(top.line, line - 1)
          top.line = line
          break
        }
        case 'end':
          if (!close(line, (kind) => CLOSED_BY_END.has(kind))) return null
          break
        case 'until':
          if (!close(line, (kind) => kind === 'repeat')) return null
      }
    }
  }
  return open.length ? null : regions
}
