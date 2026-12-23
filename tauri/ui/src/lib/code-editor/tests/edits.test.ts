import { expect, test } from 'vitest'
import {
  deleteAfter,
  deleteBefore,
  deleteLines,
  deleteWordAfter,
  deleteWordBefore,
  duplicateLines,
  newLine,
  outdent,
  tab,
  toggleComment,
} from '../edits'
import { html } from '../html'
import { lua } from '../lua'
import { run } from './states'

test.each([
  ['\t  a|', '\t  a\n\t  |'],
  // Not more than is before the caret
  ['\t | a', '\t \n\t | a'],
  ['|\ta', '\n|\ta'],
  // From the line where the selection starts; what is after the caret stays
  [' a<<b\n    c>> ', ' a\n | '],
  ['if x then|', 'if x then\n|'],
  [' a|\n\tb|', ' a\n |\n\tb\n\t|'],
])('Enter: %j', (before, after) => {
  expect(run(newLine, before)).toBe(after)
})

test.each([
  ['a|b', 'a\t|b', 'a   |b'],
  ['\ta|b', '\ta\t|b', '\ta   |b'],
  // A selection in a line is replaced
  ['a<<bc>>d', 'a\t|d', 'a   |d'],
  // Over lines it indents, but not lines without anything
  ['<<a\n\n  b>>', '<<\ta\n\n\t  b>>', '<<    a\n\n      b>>'],
  // The line where the selection only ends isn't part of it
  ['a<<b\nc\n>>d', '\ta<<b\n\tc\n>>d', '    a<<b\n    c\n>>d'],
  ['<<a\nb>>\nc|d', '<<\ta\n\tb>>\n\tc|d', '<<    a\n    b>>\n    c|d'],
])('Tab: %j', (before, tabs, spaces) => {
  expect(run(tab, before)).toBe(tabs)
  expect(run(tab, before, { spaces: true })).toBe(spaces)
})

test.each([
  ['\t\ta|', '\ta|'],
  ['      a|', '  a|'],
  ['  a|', 'a|'],
  // A tab or spaces, not both
  ['  \ta|', '\ta|'],
  ['<<\ta\n    b\nc>>', '<<a\nb\nc>>'],
  ['a|', 'a|'],
])('Shift+Tab: %j', (before, after) => {
  expect(run(outdent, before)).toBe(after)
})

test.each([
  ['        |a', '    |a'],
  ['      |a', '    |a'],
  ['  |a', '|a'],
  // Each caret by itself
  ['    |a\n        |b\nc|', '|a\n    |b\n|'],
])('Backspace in the indentation: %j', (before, after) => {
  expect(run(deleteBefore, before, { spaces: true })).toBe(after)
  if (!before.includes('\n')) expect(run(deleteBefore, before)).toBe(before.replace(' |', '|'))
})

test.each([
  // Not in the indentation, or with tabs: one character
  ['\t    |', '\t   |'],
  ['a    |', 'a   |'],
  ['  <<  >>', '  |'],
  ['|a', '|a'],
  ['a\n|b', 'a|b'],
  ['a\u{1F600}|', 'a|'],
  // A mark over a letter by itself
  ['e\u0301|', 'e|'],
])('Backspace elsewhere: %j', (before, after) => {
  expect(run(deleteBefore, before, { spaces: true })).toBe(after)
})

test.each([
  ['|    a', '|   a'],
  ['a|\nb', 'a|b'],
  ['a|', 'a|'],
  ['|\u{1F600}a', '|a'],
  ['a<<b>>c|d', 'a|c|'],
])('Delete: %j', (before, after) => {
  expect(run(deleteAfter, before, { spaces: true })).toBe(after)
})

test.each([
  ['local  x|', 'local  |', 'local  x|'],
  ['local  |x', '|x', 'local  |'],
  ['ab|cd', '|cd', 'ab|'],
  ['a\n|b', 'a|b', 'a\n|'],
  ['a|\nb', '|\nb', 'a|b'],
  ['a<<b>>c', 'a|c', 'a|c'],
])('Ctrl+Backspace and Ctrl+Delete: %j', (text, before, after) => {
  expect(run(deleteWordBefore, text)).toBe(before)
  expect(run(deleteWordAfter, text)).toBe(after)
})

test.each([
  ['a|', '-- a|'],
  // The caret at the place itself stays before it
  ['|a', '|-- a'],
  ['-- a|', 'a|'],
  ['--a|', 'a|'],
  ['\t--  a|', '\t a|'],
  // The smallest indentation counts, in characters, and blank lines don't
  ['<<\t\ta\n\n    b>>', '<<\t\t-- a\n\n  --   b>>'],
  // One that isn't: all get another
  ['<<-- a\nb>>', '<<-- -- a\n-- b>>'],
  ['|\n ', '|\n '],
  ['a|\nb\nc|', '-- a|\nb\n-- c|'],
])('Ctrl+/: %j', (before, after) => {
  expect(run(toggleComment, before, { language: lua })).toBe(after)
})

test('Ctrl+/ without comments in the language', () => {
  expect(run(toggleComment, 'a|', { language: html })).toBe('a|')
  expect(run(toggleComment, 'a|')).toBe('a|')
})

test.each([
  ['a|b\nc', 'ab\na|b\nc'],
  ['<<a\nb>>', 'a\nb\n<<a\nb>>'],
  ['a|a\nb|\nc\nd|', 'aa\nb\na|a\nb|\nc\nd\nd|'],
])('Ctrl+D: %j', (before, after) => {
  expect(run(duplicateLines, before)).toBe(after)
})

test.each([
  ['abc|d\nef\nghi', 'ef|\nghi'],
  // At the end the line break before goes
  ['ab\nc|d', 'a|b'],
  ['a|', '|'],
  ['x\n<<a\n>>b', 'x\n|b'],
  ['a|b\nc\nde|\nfgh', 'c|\nfg|h'],
  // Not between the halves of a character
  ['abc|\nab\u{1F600}c', 'ab|\u{1F600}c'],
])('Ctrl+Shift+K: %j', (before, after) => {
  expect(run(deleteLines, before)).toBe(after)
})
