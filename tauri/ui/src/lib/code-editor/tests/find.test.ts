import { expect, test } from 'vitest'
import { expand, findPlain, findRegex, indexOf, lastBefore, nextFrom, type Matches, type Query } from '../find'

const query = (text: string, options: Partial<Query> = {}): Query => ({
  text,
  matchCase: false,
  wholeWord: false,
  regex: false,
  ...options,
})
const places = ({ from, to }: Matches) => Array.from(from, (at, index) => `${at}-${to[index]}`).join(' ')

test.each([
  ['aa aA', 'aa', {}, '0-2 3-5'],
  ['aa aA', 'aa', { matchCase: true }, '0-2'],
  // They don't overlap
  ['aaaaa', 'aa', {}, '0-2 2-4'],
  ['foo food _foo foo', 'foo', { wholeWord: true }, '0-3 14-17'],
  // A sign at its edge has no word to be part of
  ['f(x (x) a(xy', '(x', { wholeWord: true }, '1-3 4-6'],
  ['a.c abc', '.', {}, '1-2'],
  ['É é', 'é', {}, '0-1 2-3'],
  ['ab', '', {}, ''],
])('plain: %j for %j %j', (text, wanted, options, expected) => {
  expect(places(findPlain(text, query(wanted, options)))).toBe(expected)
})

test.each([
  ['a1\nb22', '\\d+', {}, '1-2 4-6'],
  // Each line by itself
  ['ab\ncd', '^.', {}, '0-1 3-4'],
  ['ab\ncd', '.$', {}, '1-2 4-5'],
  ['a\nb', 'a\\s*b|a\\nb', {}, ''],
  // What is empty can't be selected
  ['baab', 'a*', {}, '1-3'],
  ['foo food', 'foo', { wholeWord: true }, '0-3'],
  ['Ab', 'a', { matchCase: true }, ''],
  ['x "y"', '\\"', {}, '2-3 4-5'],
  ['é1', '\\p{L}', {}, '0-1'],
])('expression: %j for %j %j', (text, wanted, options, expected) => {
  expect(places(findRegex(text, query(wanted, { regex: true, ...options })))).toBe(expected)
})

test.each(['(', '[a', '(?i)a', '\\q', '(?>a)', '\\p{IsGreek}'])('%j is no expression here', (text) => {
  expect(() => findRegex('a', query(text, { regex: true }))).toThrow()
})

test.each([
  ['\\Aa', '0-1 6-7'],
  ['a\\z', '4-5 6-7'],
])('%j anchors each line in browsers that support it', (pattern, expected) => {
  const search = () => findRegex('ab\nba\na', query(pattern, { regex: true }))
  try {
    new RegExp(pattern, 'giu')
  } catch {
    // Without Unicode mode the same escape could silently match a letter.
    expect(search).toThrow(SyntaxError)
    return
  }
  expect(places(search())).toBe(expected)
})

test.each([
  ['$1-$2', 'b-c'],
  ['${1}0', 'b0'],
  ['${name}', 'c'],
  ['$$1 $& $0 ${0}', '$1 bc bc bc'],
  ["$`|$'|$_|$+", 'a|d|abcd|c'],
  // What isn't there stays as it is
  ['$5 $12 ${other} $x $', '$5 $12 ${other} $x $'],
  ['\\n', '\\n'],
])('%j becomes %j', (replacement, expected) => {
  expect(expand(replacement, /(b)(?<name>c)/.exec('abcd')!)).toBe(expected)
})

test('a group that took no part is empty, and lookbehind sees the line', () => {
  expect(findRegex('ab', query('(?<=a)(x)?b', { regex: true }), '[$1]').replacements).toEqual(['[]'])
})

test('from match to match', () => {
  const matches = { from: [2, 5, 9], to: [4, 7, 11] }
  expect([0, 2, 3, 9, 10].map((at) => nextFrom(matches, at))).toEqual([0, 0, 1, 2, 0])
  expect([0, 3, 4, 8, 11].map((at) => lastBefore(matches, at))).toEqual([2, 2, 0, 1, 2])
  expect([indexOf(matches, 5, 7), indexOf(matches, 5, 6), indexOf(matches, 4, 7)]).toEqual([1, -1, -1])
  const none = { from: [], to: [] }
  expect([nextFrom(none, 0), lastBefore(none, 0)]).toEqual([-1, -1])
})
