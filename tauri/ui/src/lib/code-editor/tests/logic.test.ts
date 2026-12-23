import { expect, test } from 'vitest'
import { bracketsAt } from '../brackets'
import { FoldRanges } from '../fold-ranges'
import { moved } from '../folds'
import { lua } from '../lua'
import { contextAt, partStarts, rank, score } from '../ranking'
import type { CompletionItem } from '../types'
import { esd } from './languages'
import { stateOf } from './states'

test.each([
  // The one before the caret first
  ['(a)|(b)', '2-0'],
  ['|(b)', '0-2'],
  // Only its own kind counts
  ['( [ )|', '4-0'],
  ['(")" |) x', '5-0'],
  ['(")" )|', '5-0'],
  ['")|"', 'none'],
  ['(|', '0-null'],
  ['a|b', 'none'],
  ['{\n -- }\n}|', '8-0'],
])('brackets in %j', (text, expected) => {
  const state = stateOf(text, { language: lua })
  const found = bracketsAt(state, state.selection.main.head)
  expect(found ? `${found.at}-${found.match}` : 'none').toBe(expected)
})

test('a bracket too far away is none', () => {
  const at = (lines: number) => bracketsAt(stateOf(`(|${'\n'.repeat(lines)})`), 1)?.match
  expect([at(3000), at(3001)]).toEqual([3001, null])
})

const ranges = (text: string, language: typeof lua | null = null) => new FoldRanges(stateOf(text, { language }))

test.each([
  // Blank lines inside go with it, those after it don't, nor the line that closes
  ['a\n b\n\n c\n\nd', ['0-3']],
  ['a\n  b\n    c\n  d\ne', ['0-3', '1-2']],
  ['a\n\n\tb', ['0-2']],
  // A tab is four columns
  ['    a\n\tb\n\t c', ['1-2']],
  ['a\nb', []],
  ['', []],
])('folds by indentation: %j', (text, expected) => {
  const all = ranges(text)
  const found = text.split('\n').flatMap((_, line) => (all.canFold(line) ? [`${line}-${all.endOf(line)}`] : []))
  expect(found).toEqual(expected)
})

test('the fold that holds a line', () => {
  const text = 'a\n  b\n    c\n\n  d\ne\n\nf'
  const all = ranges(text)
  expect(text.split('\n').map((_, line) => all.headerFor(line))).toEqual([0, 1, 1, 0, 0, null, null, null])
  expect([1, 2, 0].map((line) => all.around(line))).toEqual([0, 1, null])
  // By the language, also when nothing is indented
  const blocks = ranges('function f()\nif a then\nb\nend\nc\nend', lua)
  expect([0, 1, 2, 3, 4, 5].map((line) => blocks.headerFor(line))).toEqual([0, 1, 1, 0, 0, null])
  expect(blocks.around(1)).toBe(0)
  // By indentation while the blocks don't balance
  const open = ranges('function f()\n b\n c', lua)
  expect([open.unsure, open.endOf(0)]).toEqual([true, 2])
})

test('the same line is told apart by what it is inside of', () => {
  const paths = [...ranges('a\n x\nb\n x\n x').paths()].map(({ line, path }) => `${line}: ${JSON.stringify(path)}`)
  expect(paths).toEqual(['0: "0\\na"', '1: "0\\na\\n x"', '2: "0\\nb"', '3: "0\\nb\\n x"', '4: "1\\nb\\n x"'])
})

test.each([
  ['above', { first: 0, removed: 1, inserted: 3 }, '7-9'],
  ['below', { first: 8, removed: 2, inserted: 1 }, '5-7'],
  ['in the first line', { first: 5, removed: 1, inserted: 1 }, '5-7'],
  ['splitting the first line', { first: 5, removed: 1, inserted: 2 }, '5-8'],
  ['inside', { first: 6, removed: 1, inserted: 2 }, '5-8'],
  ['joining the first line with the next', { first: 5, removed: 2, inserted: 1 }, ''],
  ['over the first line', { first: 4, removed: 2, inserted: 1 }, ''],
])('a fold after an edit %s', (_, change, expected) => {
  expect([...moved(new Map([[5, 7]]), [change])].map((fold) => fold.join('-')).join()).toBe(expected)
})

test.each([
  ['ai:Ge|t', { prefix: 'Ge', start: 3, end: 6, separator: ':', receiver: 'ai' }],
  ['f():x|', { prefix: 'x', start: 4, end: 5, separator: ':', receiver: null }],
  ['a.b.|', { prefix: '', start: 4, end: 4, separator: '.', receiver: 'b' }],
  ['a..b|', { prefix: 'b', separator: null, receiver: null }],
  ['1.5|', { prefix: '5', separator: null, receiver: null }],
  ['"a|b"', { inString: true, inComment: false, prefix: 'a' }],
  ['"ab"|', { inString: false }],
  ['"ab|', { inString: true }],
  ['"|', { inString: true }],
  // The C# takes these two for still open
  ['"C:\\\\"|', { inString: false }],
  ['--[[ x ]]|', { inComment: false }],
  ['--[[ x|', { inComment: true }],
  ['a --|', { inComment: true, inString: false }],
  ['--[[\n x|', { inComment: true }],
])('what stands at the caret in %j', (text, expected) => {
  const state = stateOf(text, { language: lua })
  expect(contextAt(state, state.selection.main.head, false)).toMatchObject(expected)
})

test('a string of another language', () => {
  const state = stateOf('"a\\"|', { language: esd })
  expect(contextAt(state, 4, false).inString).toBe(true)
})

test.each([
  ['getDist', [0, 3]],
  ['HTTPServer', [0, 4]],
  ['TARGET_ENE_0', [0, 7, 11]],
  ['Goal12Act', [0, 4, 6]],
  ['_self__x', [1, 7]],
  ['ABC', [0]],
])('the parts of %s', (name, expected) => {
  expect(partStarts(name)).toEqual(expected)
})

test.each([
  ['GetDist', 'Get', 0],
  ['GetDist', '', 0],
  ['GetDist', 'get', 1],
  ['GetDist', 'dist', 2],
  ['TARGET_ENE_0', 'ENE', 2],
  ['GetDist', 'gd', 2],
  // Parts may be left out, but not one letter's
  ['GetNearestDist', 'gd', 2],
  ['GetDist', 'd', 2],
  ['GetDist', 'dg', null],
  ['GetDist', 'ist', 3],
  ['GetDist', 'x', null],
  ['GetDist', 'GetDistance', null],
])('%s for "%s" scores %s', (name, typed, expected) => {
  expect(score(name, typed)).toBe(expected)
})

test('the order of the list', () => {
  const item = (label: string, kind: CompletionItem['kind'], detail?: string) => ({ label, kind, detail })
  const labels = (items: CompletionItem[], typed: string) => rank(items, typed).map(({ label }) => label)
  // How well it fits, then what it is, how long it is, and the name
  expect(
    labels(
      [
        item('budget', 'method'),
        item('getb', 'word'),
        item('GETA', 'function'),
        item('getlong', 'constant'),
        item('geta', 'word'),
        item('getc', 'function'),
        item('getcc', 'function'),
        item('getm', 'method'),
        item('nothing', 'method'),
      ],
      'get',
    ),
  ).toEqual(['getm', 'getc', 'getcc', 'getlong', 'geta', 'getb', 'GETA', 'budget'])
  // The first one with a name counts
  expect(rank([item('aa', 'method', 'mine'), item('aa', 'word')], 'a')).toEqual([item('aa', 'method', 'mine')])
  const many = Array.from({ length: 300 }, (_, at) => item(`n${at}`, 'word'))
  expect(rank(many, 'n')).toHaveLength(200)
})
