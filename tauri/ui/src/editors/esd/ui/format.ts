/** How the blocks look (`EsdFormat.cs`, `EsdStateView.cs`), and what is worked out from the rows of a machine. */
import { t, type IconName } from '$lib/kit'
import type {
  EsdBlockAt,
  EsdBlockRow,
  EsdChip,
  EsdChipLook,
  EsdCommandStyle,
  Flow,
  Label,
} from '../../../bindings/ed-esd/ui'

type Row<K extends EsdBlockRow['kind']> = Extract<EsdBlockRow, { kind: K }>
export type ConditionRow = Row<'Condition'>

const COMMANDS: Record<EsdCommandStyle, string> = {
  Known: '#388c5c',
  Unknown: '#4d4d4d',
  Call: '#9e428c',
  Return: '#9e3838',
}
/** Muted, so that white text is readable on them. */
export function blockColor(row: EsdBlockRow): string {
  switch (row.kind) {
    case 'Command':
      return COMMANDS[row.style]
    case 'Condition':
      return row.isAlways ? '#4d6685' : '#336bb3'
    case 'State':
      return row.isStart ? '#9e4d2e' : '#8c334d'
    case 'Function':
      return '#8c334d'
    default:
      return '#5c5c66'
  }
}

export const CHIPS: Record<EsdChipLook, string> = {
  Function: '#29858f',
  UnknownFunction: '#57666b',
  Operator: '#5c8f38',
  Literal: '#ebebeb',
  Enum: '#d9cc99',
  Arg: '#f2bf40',
  Register: '#d98c40',
  Status: '#8c8c94',
  Undecoded: '#9e3838',
}
/** Dark text goes on the light ones. */
export const isLight = (look: EsdChipLook) => ['Literal', 'Enum', 'Arg', 'Register'].includes(look)

/** The target of a transition in the code: its colour, its picture and its words. */
export const FLOWS: Record<Flow, { color: string; icon?: IconName; key: string }> = {
  None: { color: '#f2d9d9', key: 'ESD_States_State_Title' },
  Missing: { color: '#e05050', key: 'ESD_States_State_Title' },
  Inline: { color: '#b3b3bd', icon: 'LongArrowDown', key: '' },
  Next: { color: '#ccccd1', icon: 'LongArrowDown', key: 'ESD_Code_Next_Chip' },
  Forward: { color: '#f2d9d9', icon: 'LongArrowRight', key: 'ESD_Code_Forward_Chip' },
  Repeat: { color: '#cce6bf', icon: 'Repeat', key: 'ESD_Code_Repeat_Chip' },
  Goto: { color: '#f2a659', key: 'ESD_Code_Goto_Chip' },
}

const LABELS: Record<Label, string> = {
  If: 'ESD_Code_If',
  ElseIf: 'ESD_Code_Else_If',
  Else: 'ESD_Code_Else',
  When: 'ESD_Code_When',
  Then: 'ESD_Code_Then',
  GoTo: 'ESD_Code_Go_To',
  CallDone: 'ESD_Code_Call_Done',
}
export const wordOf = ({ branch, isAlways }: ConditionRow) =>
  t(branch ? LABELS[branch.label] : isAlways ? 'ESD_States_Always' : 'ESD_States_If')

export const SECTIONS = {
  Entry: 'ESD_Section_Entry',
  During: 'ESD_Section_While',
  Exit: 'ESD_Section_Exit',
  Pass: 'ESD_Section_Pass',
} as const

/** In rem, with the gap under them. */
const heightOf = (row: EsdBlockRow) =>
  row.kind === 'ConditionEnd'
    ? 0.75
    : row.kind === 'Section'
      ? 1.4
      : row.kind === 'Function' || (row.kind === 'State' && !row.step?.inline)
        ? 2.1
        : 1.75
export const GAP = 0.15

/** Where each row begins, and at last where they end. A state stands apart from what is before it. */
export function topsOf(rows: readonly EsdBlockRow[]): number[] {
  const tops = [0]
  for (const row of rows) tops.push(tops.at(-1)! + heightOf(row))
  return tops
}

/** The last row that begins at or before a place. */
export function rowAt(tops: readonly number[], y: number): number {
  let low = 0
  let high = Math.max(0, tops.length - 2)
  while (low < high) {
    const middle = Math.ceil((low + high) / 2)
    if (tops[middle]! <= y) low = middle
    else high = middle - 1
  }
  return low
}

export const atOf = (row: EsdBlockRow | undefined): EsdBlockAt | undefined =>
  row && row.block !== null && row.state !== null ? { block: row.block, state: row.state } : undefined
export const isSame = (a: EsdBlockAt | null | undefined, b: EsdBlockAt | null | undefined) =>
  !!a && !!b && a.block === b.block && a.state === b.state

/** The next row that can be selected. */
export function step(rows: readonly EsdBlockRow[], from: number, down: boolean): number | undefined {
  for (let at = from + (down ? 1 : -1); at >= 0 && at < rows.length; at += down ? 1 : -1) {
    if (atOf(rows[at])) return at
  }
  return undefined
}

/** The next row that the search found, after the selected one and round to the first. */
export const nextMatch = (matches: readonly number[], from: number): number | undefined =>
  matches.find((row) => row > from) ?? matches[0]

/** A chip as one line of text. */
export function lineOf({ look, text, inside }: EsdChip): string {
  if (look === 'Operator' && inside.length === 2) {
    const side = (chip: EsdChip) => (chip.look === 'Operator' ? `(${lineOf(chip)})` : lineOf(chip))
    return `${side(inside[0]!)} ${text} ${side(inside[1]!)}`
  }
  if (look === 'Function' || look === 'UnknownFunction') return `${text}(${inside.map(lineOf).join(', ')})`
  return text
}
export const shortened = (text: string, most: number) => (text.length > most ? `${text.slice(0, most - 1)}…` : text)

/** The search of a list on the page, with `+`, `|` and `!`. `exact`: a term has to be the whole text. */
export function isMatch(search: string, exact: boolean, texts: string[]): boolean {
  if (!search.trim()) return true
  const all = texts.map((text) => text.toLowerCase().trim())
  const has = (term: string) => {
    const isNot = term.startsWith('!')
    const wanted = (isNot ? term.slice(1) : term).trim()
    return all.some((text) => (exact ? text === wanted : text.includes(wanted))) !== isNot
  }
  return search
    .toLowerCase()
    .split('|')
    .some((terms) => terms.split('+').every((term) => has(term.trim())))
}
