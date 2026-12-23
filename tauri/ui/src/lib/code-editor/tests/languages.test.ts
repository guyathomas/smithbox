import { Text } from '@codemirror/state'
import { expect, test } from 'vitest'
import { html } from '../html'
import { lua } from '../lua'
import { viewOf } from '../text'
import { Tokens } from '../tokens'
import type { Language } from '../types'
import { emevd, esd } from './languages'

/** The tokens of a text, a line each: `keyword:local name:x`. What has no token is left out. */
function tokens(language: Language, text: string): string[] {
  const doc = Text.of(text.split('\n'))
  const all = new Tokens(language, doc)
  return Array.from({ length: doc.lines }, (_, line) =>
    all
      .of(line)
      .map(({ start, end, kind }) => `${kind}:${doc.line(line + 1).text.slice(start, end)}`)
      .join(' '),
  )
}

test.each([
  ['local x = 1', 'keyword:local operator:= number:1'],
  // Names
  ['self.type(x)', 'builtin:self operator:. builtin:type operator:( operator:)'],
  [
    'ai:GetDist  (TARGET_ENE_0, A, A1)',
    'operator:: function:GetDist operator:( constant:TARGET_ENE_0 operator:, operator:, constant:A1 operator:)',
  ],
  ['f"text" g{} _ __ _1', 'string:"text" operator:{}'],
  ['name über goto', ''],
  // Comments
  ['x --[ no block', 'comment:--[ no block'],
  ['a --[[b]] c-- d', 'comment:--[[b]] comment:-- d'],
  // Strings
  [`'a"\\'b' "c`, `string:'a"\\'b' string:"c`],
  ['"C:\\\\" x', 'string:"C:\\\\"'],
  ['"a\\', 'string:"a\\'],
  ['[[a]]..[==[b]=]c]==]', 'string:[[a]] operator:.. string:[==[b]=]c]==]'],
  // Numbers, as Lua 5.1 itself reads them
  [
    '0xFF 1.5e-3 1e 1e+ .5 1.2.3 1..2',
    'number:0xFF number:1.5e-3 number:1 number:1 operator:+ number:.5 number:1.2.3 number:1..2',
  ],
  ['a...5', 'operator:... number:5'],
  ['0x1p4 5LL', 'number:0x1p4 number:5 constant:LL'],
  // Signs go together
  ['a~=b==-c', 'operator:~= operator:==-'],
  ['x=--y', 'operator:= comment:--y'],
  ['$ @ ? ` \\', ''],
])('Lua: %s', (line, expected) => {
  expect(tokens(lua, line)).toEqual([expected])
})

test('Lua: long strings and comments go on over lines', () => {
  expect(tokens(lua, 'x = [=[ a\n]] end\n]=] end\n--[[ b\nif\n]] if')).toEqual([
    'operator:= string:[=[ a',
    'string:]] end',
    'string:]=] keyword:end',
    'comment:--[[ b',
    'comment:if',
    'comment:]] keyword:if',
  ])
})

test.each([
  [
    '<font color="#C0C0C0">a</font>',
    'operator:< keyword:font builtin:color operator:= string:"#C0C0C0" operator:> operator:</ keyword:font operator:>',
  ],
  ['<?keyicon@31?> x', 'operator:<? keyword:keyicon@31 operator:?>'],
  [
    "<img src='img://a.png' height=20/>",
    "operator:< keyword:img builtin:src operator:= string:'img://a.png' builtin:height operator:= string:20 operator:/>",
  ],
  ['a < b & c > d', ''],
  ['&amp; &#12; &#x1F; &no &;', 'constant:&amp; constant:&#12; constant:&#x1F;'],
  ['a<!-- b -->c<!-- d', 'comment:<!-- b --> comment:<!-- d'],
  ['<!DOCTYPE html>', 'operator:<! keyword:DOCTYPE builtin:html operator:>'],
  ['</>', 'operator:</ operator:>'],
])('HTML: %s', (line, expected) => {
  expect(tokens(html, line)).toEqual([expected])
})

test('HTML: tags, values and comments go on over lines', () => {
  expect(tokens(html, '<a\nb="c\nd" e=\'f\ng\'>h<!--\n<i>\n-->j')).toEqual([
    'operator:< keyword:a',
    'builtin:b operator:= string:"c',
    'string:d" builtin:e operator:= string:\'f',
    "string:g' operator:> comment:<!--",
    'comment:<i>',
    'comment:-->',
  ])
})

test('the languages of other editors fit', () => {
  expect(tokens(emevd, 'event 100 restart: # "a"\n  IfEventFlag(MAIN, On, TargetType, -1.5f, X4_4) "a\\" b')).toEqual([
    'keyword:event number:100 keyword:restart operator:: comment:# "a"',
    'function:IfEventFlag operator:( constant:MAIN operator:, constant:On operator:, constant:TargetType operator:, operator:- number:1.5f operator:, builtin:X4_4 operator:) string:"a\\"',
  ])
  expect(tokens(esd, 'def t100(arg1) state 1:\nif GetFlag (r0) >= 0x1F and "a\\"b": goto 2')).toEqual([
    'keyword:def function:t100 operator:( builtin:arg1 operator:) keyword:state number:1 operator::',
    'keyword:if function:GetFlag operator:( builtin:r0 operator:) operator:>= number:0x1F string:"a\\"b" operator:: keyword:goto number:2',
  ])
})

/** `header-last` of each fold. */
const regions = (text: string) => {
  const doc = Text.of(text.split('\n'))
  const all = new Tokens(lua, doc)
  const found = lua.folds!(viewOf(doc), (line) => all.of(line))
  return found && [...found].map(([header, last]) => `${header}-${last}`).sort()
}

test.each([
  ['function f()\n a\nend', ['0-1']],
  // What closes at once hides nothing
  ['function f()\nend\nif x then y() end', []],
  ['if a then\n b\nelseif c then\n d\nelse\n e\nend', ['0-1', '2-3', '4-5']],
  ['for i = 1, 2 do\n while x do\n  y()\n end\nend', ['0-3', '1-2']],
  ['do\n a\nend\nrepeat\n b\nuntil c', ['0-1', '3-4']],
  ['t = {\n a = {\n  1,\n },\n}', ['0-3', '1-2']],
  // Two on one line: the longer one
  ['f({\n a,\n g = function()\n  b\n end })', ['0-3', '2-3']],
  ['x = "function {" -- if\n[[ do\n]]', []],
  // The C# takes this do for the one of the loop
  ['while (function() do x() end return y end)() do\n z\nend', ['0-1']],
  ['if x then\n y', null],
  ['x\nend', null],
  ['repeat\n x\nend', null],
  ['else', null],
])('Lua folds: %j', (text, expected) => {
  expect(regions(text)).toEqual(expected)
})
