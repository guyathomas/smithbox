import { isLetter, isLetterOrDigit } from './text'
import type { Language } from './types'

const TEXT = 0
const TAG = 1
const COMMENT = 2
const DOUBLE_QUOTED = 3
const SINGLE_QUOTED = 4

const SPACE = /\s/
const ENTITY = /&(?:#[xX][0-9a-fA-F]+|#[0-9]+|[A-Za-z0-9]+);/y

const isNameChar = (char: string) => isLetterOrDigit(char) || '-_:.@'.includes(char)
/** `/>` or `?>`. */
const closesTag = (line: string, at: number) => (line[at] === '/' || line[at] === '?') && line[at + 1] === '>'

/** After the text that is looked for, or the end of the line. */
function after(line: string, what: string, from: number): { end: number; found: boolean } {
  const at = line.indexOf(what, from)
  return at < 0 ? { end: line.length, found: false } : { end: at + what.length, found: true }
}

/**
 * Markup as in the game's texts: `<font color="#C0C0C0">`, `<?keyicon@31?>`, `&amp;`. It isn't checked: a `<` opens a tag when
 * a letter, `/`, `?` or `!` follows, so `a < b` stays text.
 */
export const html: Language = {
  name: 'HTML',

  tokenize(line, state, emit) {
    let at = 0
    while (at < line.length) {
      const start = at
      const char = line[at]!
      if (state === COMMENT) {
        const { end, found } = after(line, '-->', at)
        emit(start, (at = end), 'comment')
        if (found) state = TEXT
      } else if (state === DOUBLE_QUOTED || state === SINGLE_QUOTED) {
        const { end, found } = after(line, state === DOUBLE_QUOTED ? '"' : "'", at)
        emit(start, (at = end), 'string')
        if (found) state = TAG
      } else if (state === TAG) {
        if (SPACE.test(char)) {
          at++
        } else if (char === '>' || closesTag(line, at)) {
          emit(start, (at += char === '>' ? 1 : 2), 'operator')
          state = TEXT
        } else if (char === '"' || char === "'") {
          const { end, found } = after(line, char, at + 1)
          emit(start, (at = end), 'string')
          if (!found) state = char === '"' ? DOUBLE_QUOTED : SINGLE_QUOTED
        } else if (char === '=' || char === '/' || char === '?') {
          emit(start, ++at, 'operator')
        } else {
          while (at < line.length && !SPACE.test(line[at]!) && !'=>"\''.includes(line[at]!) && !closesTag(line, at))
            at++
          // A value without quotes, or the name of an attribute
          emit(start, at, line.slice(0, start).trimEnd().endsWith('=') ? 'string' : 'builtin')
        }
      } else if (line.startsWith('<!--', at)) {
        const { end, found } = after(line, '-->', at + 4)
        emit(start, (at = end), 'comment')
        if (!found) state = COMMENT
      } else if (char === '<' && (isLetter(line[at + 1] ?? '') || '/?!'.includes(line[at + 1] ?? ' '))) {
        at++
        if ('/?!'.includes(line[at]!)) at++
        emit(start, at, 'operator')
        const name = at
        while (at < line.length && isNameChar(line[at]!)) at++
        if (at > name) emit(name, at, 'keyword')
        state = TAG
      } else {
        ENTITY.lastIndex = at
        if (char === '&' && ENTITY.test(line)) emit(start, (at = ENTITY.lastIndex), 'constant')
        else at++
      }
    }
    return state
  },
}
