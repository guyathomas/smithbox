import { expect, test } from 'vitest'
import type { MassEditHelp } from '../../../bindings/ed-param/mass_edit_engine'
import { follow, isFilled, sections, write, writeArgument, type Part, type Section } from './autofill'
import { matches, pageOfCommands } from './filter'
import { help } from './testing'

/** `<section>: <entry> [argument, ..]`, with a `!` before to invert and `&&` at the end for another condition. */
type Pick = [section: string, entry: string, ...args: string[]]

/** Goes through the menu as the user does. */
function walk(part: Part, picks: Pick[], given: MassEditHelp = help): string {
  let written = ''
  let now: Section[] = sections(given, part)
  picks.forEach(([title, name, ...rest], at) => {
    const invert = name.startsWith('!')
    const more = rest.at(-1) === '&&'
    const args = more ? rest.slice(0, -1) : rest
    const section = now.find((section) => section.title === `PARAM_MassEdit_AutoFill_Select_${title}`)!
    const entry = section.entries.find((entry) => entry.name === (invert ? name.slice(1) : name))!
    expect(isFilled(entry, args)).toBe(true)
    expect([invert && !section.canInvert, more && !section.others]).toEqual([false, false])
    written += write(given, section, entry, { args, invert, more })
    now = follow(section, more)
    expect(now.length > 0, `after ${title}`).toBe(at < picks.length - 1)
  })
  return written
}

const titles = (sections: Section[]) =>
  sections.map(({ title }) => title.replace('PARAM_MassEdit_AutoFill_Select_', ''))

test('commands as the C# writes them', () => {
  const commands: [string, Pick[]][] = [
    [
      'selection: hp: = 5;',
      [
        ['Param_And_Rows', 'selection'],
        ['Fields', '', 'hp'],
        ['Field_Op', '=', '5'],
      ],
    ],
    [
      'selection && modified: !prop hp 1: replace a:b;',
      [
        ['Param_And_Rows', 'selection', '&&'],
        ['Rows', 'modified'],
        ['Fields', '!prop', 'hp', '1'],
        ['Field_Op', 'replace', 'a', 'b'],
      ],
    ],
    [
      'clipboard: paste;',
      [
        ['Param_And_Rows', 'clipboard'],
        ['Row_Op', 'paste'],
      ],
    ],
    [
      '!param Npc.* && modified: id 1 && !name x: Name: + "a b";',
      [
        ['Params', '!param', 'Npc.*', '&&'],
        ['Params', 'modified'],
        ['Rows', 'id', '1', '&&'],
        ['Rows', '!name', 'x'],
        ['Fields', '', 'Name'],
        ['Field_Op', '+', '"a b"'],
      ],
    ],
    [
      'param x: id 1: copyN 2;',
      [
        ['Params', 'param', 'x'],
        ['Rows', 'id', '1'],
        ['Row_Op', 'copyN', '2'],
      ],
    ],
    [
      'param x: id 1 && !name y: !hp: = 5;',
      [
        ['Params', 'param', 'x'],
        ['Rows', 'id', '1', '&&'],
        ['Rows', '!name', 'y'],
        ['Fields', '!', 'hp'],
        ['Field_Op', '=', '5'],
      ],
    ],
    ['clear;', [['Global_Op', 'clear']]],
    ['newvar a:1;', [['Global_Op', 'newvar', 'a', '1']]],
    [
      'vars a: + 1;',
      [
        ['Variables', 'vars', 'a'],
        ['Value_Op', '+', '1'],
      ],
    ],
  ]
  for (const [text, picks] of commands) expect(walk('Command', picks)).toBe(text)
})

test('searches for the lists have no end and no default filter', () => {
  expect(
    walk('Params', [
      ['Params', 'modified', '&&'],
      ['Params', '!param', 'x'],
    ]),
  ).toBe('modified && !param x')
  expect(walk('Rows', [['Rows', 'name', '$a']])).toBe('name $a')
  expect(walk('Fields', [['Fields', 'prop', 'hp', '1']])).toBe('prop hp 1')
  expect(sections(help, 'Fields')[0]!.entries.map(({ name }) => name)).toEqual(['prop'])
})

test('arguments with a meaning of their own', () => {
  const operation = (...pick: string[]) => walk('Operation', [['Field_Op', ...pick] as unknown as Pick])
  // They would end the argument
  expect(operation('replace', 'a:b', 'c;d')).toBe('replace a\\:b:c\\;d;')
  expect(operation('=', '"1\\;2:"')).toBe('= "1\\;2\\:";')
  const rows: Pick[] = [
    ['Param_And_Rows', 'selection', '&&'],
    ['Rows', 'name', 'a: b'],
    ['Row_Op', 'paste'],
  ]
  expect(walk('Command', rows)).toBe('selection && name a\\: b: paste;')
  // Nothing is behind the search of a list
  expect(walk('Rows', [['Rows', 'name', 'a: b']])).toBe('name a: b')

  // They would be variables
  expect(operation('replacex', '(a)', '$1x')).toBe('replacex (a):"$1x";')
  expect(operation('replacex', '$', '${n}:')).toBe('replacex "$":"${n}\\:";')
  expect(operation('replacex', 'a$', '$speed')).toBe('replacex a$:$speed;')
  expect(operation('=', '$5')).toBe('= "$5";')
  expect(operation('=', '$speed')).toBe('= $speed;')
  const numbered = { ...help, variables: [{ name: '1', value: 'a' }] }
  expect(walk('Operation', [['Field_Op', 'replacex', 'a', '$1']], numbered)).toBe('replacex a:$1;')

  // They would take away what is behind them
  expect(operation('+', 'A\\')).toBe('+ "A\\";')
  expect(operation('replace', '\\', '/')).toBe('replace "\\":/;')
  expect(walk('Command', [rows[0]!, ['Rows', 'name', 'A\\\\'], rows[2]!])).toBe('selection && name A\\\\ : paste;')
})

test('what a command can begin with', () => {
  const all = sections(help, 'Command')
  expect(titles(all)).toEqual(['Param_And_Rows', 'Params', 'Global_Op', 'Variables'])
  expect(all.map(({ canInvert, others }) => [canInvert, !!others])).toEqual([
    [false, true],
    [true, true],
    [false, false],
    [false, false],
  ])
  expect(titles(sections({ ...help, variables: [] }, 'Command'))).not.toContain('Variables')
  // As the C#: of rows that were given only one more condition
  const [rows] = follow(all[0]!, true)
  expect([rows!.canInvert, rows!.others]).toEqual([false, undefined])
})

test('functions for arguments', () => {
  const [field, own] = help.operations.filter(({ kind }) => kind === 'Argument')
  expect(writeArgument(field!, ['hp'])).toBe('field hp')
  expect(writeArgument(own!, [])).toBe('self')
  expect(isFilled(field!, [''])).toBe(false)
})

test('the filter for lists of the page', () => {
  expect(matches('', 'x')).toBe(true)
  expect(matches('npc + !think', 'NpcParam')).toBe(true)
  expect(matches('npc + !think', 'NpcThinkParam')).toBe(false)
  expect(matches('bullet | think', 'NpcThinkParam')).toBe(true)
  expect(matches('!', 'a!b')).toBe(true)
})

test('quick commands in pages', () => {
  const commands = ['clear;', 'a: 1;', 'b: 2;', 'a: 3']
  const labels = (filter: string, size: number, page: number) => {
    const shown = pageOfCommands(commands, filter, size, page)
    return [shown.entries.map(({ index, label }) => `${index} ${label}`), shown.page, shown.pages]
  }
  expect(labels('', 3, 0)).toEqual([['0 clear', '1 a: 1', '2 b: 2'], 0, 2])
  expect(labels('', 3, 1)).toEqual([['3 a: 3'], 1, 2])
  // The filter is about all of them, not only those of the page
  expect(labels('a:', 1, 1)).toEqual([['3 a: 3'], 1, 2])
  // The page of one that was removed
  expect(labels('', 3, 9)).toEqual([['3 a: 3'], 1, 2])
  expect(labels('x', 0, 0)).toEqual([[], 0, 1])
})
