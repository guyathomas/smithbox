import { Text } from '@codemirror/state'
import { expect, test } from 'vitest'
import { lua } from '../lua'
import { classOf, foldCase, lineEnding, runAt, screenColumn, wordLeft, wordRight } from '../text'
import { tokensOf, Tokens } from '../tokens'
import { Words } from '../words'
import { stateOf } from './states'

test('classes of characters', () => {
  const classes = [' ', '\t', '\u00a0', '\u3000', '\ufeff', 'a', 'é', '獣', '٣', '_', '\ud83d', '½', '-', '('].map(
    classOf,
  )
  expect(classes.join(' ')).toBe('space space space space symbol word word word word word word symbol symbol symbol')
})

test.each([
  // Skips white space, then one run
  ['local  x', 8, 7, 8],
  ['local  x', 7, 0, 8],
  ['local  x', 5, 0, 8],
  ['local  x', 0, 0, 5],
  ['a.b(c)', 3, 2, 4],
  ['a == b', 4, 2, 6],
  ['   ', 2, 0, 3],
])('words in %j at %i', (line, at, left, right) => {
  expect([wordLeft(line, at), wordRight(line, at)]).toEqual([left, right])
})

test.each([
  ['ab  cd', 1, 'ab'],
  ['ab  cd', 2, '  '],
  ['ab  cd', 6, 'cd'],
  ['ab()', 4, '()'],
  ['', 0, ''],
])('the run in %j at %i', (line, at, expected) => {
  const { start, end } = runAt(line, at)
  expect(line.slice(start, end)).toBe(expected)
})

test('columns of the screen, line endings and case', () => {
  expect([0, 1, 2, 3].map((column) => screenColumn('\ta\tb', column, 4))).toEqual([0, 4, 5, 8])
  expect(screenColumn('\u{1f600}\tx', 3, 4)).toBe(4)
  expect(['a\r\nb\nc', 'a\rb\r\n', 'a\nb\r\n', 'a'].map(lineEnding)).toEqual(['\r\n', '\r', '\n', '\n'])
  // Positions stay what they are
  expect(foldCase('Straße ŉ ÉA')).toBe('STRAßE ŉ ÉA')
})

/** The same edits every time. */
function* edits(count: number) {
  let seed = 7
  const next = (below: number) => (seed = (seed * 48271) % 2147483647) % below
  const parts = ['a', ' ', '\n', '"', '--[[', ']]', '--', '[=[', 'end\n', 'ai:Get', '\n\n', '.Dist', '', '']
  for (let done = 0; done < count; done++) yield { next, insert: parts[next(parts.length)]! }
}

test('tokens and names after an edit are those of the new text', () => {
  let state = stateOf('local a = 1\n--[[ x\ny ]] b\nai:GetDist("c")\n'.repeat(5), { language: lua })
  const words = new Words(state.doc)
  for (const { next, insert } of edits(400)) {
    // Sometimes only a part has been read
    if (next(3)) state.field(tokensOf).of(next(state.doc.lines))
    const from = next(state.doc.length + 1)
    const to = Math.min(state.doc.length, from + next(9))
    const second = Math.min(state.doc.length, to + next(30))
    const tr = state.update({ changes: [{ from, to, insert }, ...(next(2) ? [{ from: second, insert }] : [])] })
    words.change(tr.changes, state.doc, tr.newDoc)
    state = tr.state
    if (next(4)) continue
    const known = state.field(tokensOf)
    const fresh = new Tokens(lua, state.doc)
    for (let line = 0; line < state.doc.lines; line++) expect(known.of(line)).toEqual(fresh.of(line))
  }
  const sorted = (counts: ReadonlyMap<string, number>) => [...counts].sort()
  expect(sorted(words.all)).toEqual(sorted(new Words(state.doc).all))
  expect(sorted(words.membersOf('ai'))).toEqual(sorted(new Words(state.doc).membersOf('ai')))
})

test('an edit reads only its lines again', () => {
  let read: string[] = []
  const language = {
    ...lua,
    tokenize: (...args: Parameters<typeof lua.tokenize>) => {
      read.push(args[0])
      return lua.tokenize(...args)
    },
  }
  let state = stateOf('a\nb\nc\nd\ne', { language })
  const last = () => state.field(tokensOf).of(state.doc.lines - 1)
  last()
  read = []
  state = state.update({ changes: { from: 3, insert: 'x' } }).state
  last()
  expect(read).toEqual(['bx'])
  // Until the state is the same again
  read = []
  state = state.update({ changes: { from: 0, insert: '--[[' } }).state
  last()
  expect(read).toEqual(['--[[a', 'bx', 'c', 'd', 'e'])
  read = []
  state = state.update({ changes: { from: state.doc.line(3).to, insert: ']]' } }).state
  last()
  expect(read).toEqual(['c]]', 'd', 'e'])
})

test('names of a text', () => {
  const words = new Words(
    Text.of(['ai:GetDist(x1, math.floor(2.5)) -- a Note', 'f():Get "Note" a..Name 12ab', 'self.ai.GetDist']),
  )
  expect([...words.all].filter(([, count]) => count > 1)).toEqual([
    ['ai', 2],
    ['GetDist', 2],
    ['Note', 2],
  ])
  expect(words.all.has('12ab')).toBe(false)
  expect([...words.membersOf('math').keys()]).toEqual(['floor'])
  expect([...words.membersOf('ai').keys()]).toEqual(['GetDist'])
  // Never seen: what followed any name
  const any = ['GetDist', 'floor', 'Get', 'ai']
  expect([...words.membersOf('other').keys()]).toEqual(any)
  expect([...words.membersOf(null).keys()]).toEqual(any)
})
