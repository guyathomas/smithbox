import type { ChangeDesc, Text } from '@codemirror/state'
import { memberAt } from './ranking'
import { lineChanges } from './tokens'

interface Name {
  name: string
  /** It stands after `.` or `:`, and what is before that. */
  member: boolean
  receiver: string | null
}

type Counts = Map<string, number>

const NAME = /[\p{L}\p{Nd}_]+/gu
const NUMBER = /^\p{Nd}/u

/** The names in a line, from two characters on. */
export function namesIn(text: string): Name[] {
  const names: Name[] = []
  for (const { 0: name, index } of text.matchAll(NAME)) {
    if (name.length < 2 || NUMBER.test(name)) continue
    const { separator, receiver } = memberAt(text, index)
    names.push({ name, member: separator !== null, receiver })
  }
  return names
}

function count(counts: Counts, name: string, by: 1 | -1) {
  const now = (counts.get(name) ?? 0) + by
  if (now) counts.set(name, now)
  else counts.delete(name)
}

/** Every name of a text and how often it is there, and which stood after `ai:` or `math.`. An edit reads only its lines. */
export class Words {
  readonly all: Counts = new Map()
  private readonly members: Counts = new Map()
  private readonly byReceiver = new Map<string, Counts>()
  private lines: Name[][]

  constructor(text: Text) {
    this.lines = Array.from({ length: text.lines }, (_, at) => this.add(text.line(at + 1).text))
  }

  /** The names seen after this one. After any, when it isn't known. */
  membersOf(receiver: string | null): ReadonlyMap<string, number> {
    return (receiver !== null && this.byReceiver.get(receiver)) || this.members
  }

  change(changes: ChangeDesc, before: Text, after: Text) {
    let shift = 0
    for (const { first, removed, inserted } of lineChanges(changes, before, after)) {
      const at = first + shift
      const added = Array.from({ length: inserted }, (_, line) => this.add(after.line(at + line + 1).text))
      for (const names of this.lines.slice(at, at + removed)) this.count(names, -1)
      this.lines = [...this.lines.slice(0, at), ...added, ...this.lines.slice(at + removed)]
      shift += inserted - removed
    }
  }

  private add(text: string): Name[] {
    const names = namesIn(text)
    this.count(names, 1)
    return names
  }

  private count(names: Name[], by: 1 | -1) {
    for (const { name, member, receiver } of names) {
      count(this.all, name, by)
      if (!member) continue
      count(this.members, name, by)
      if (receiver === null) continue
      const known = this.byReceiver.get(receiver) ?? new Map<string, number>()
      this.byReceiver.set(receiver, known)
      count(known, name, by)
      if (!known.size) this.byReceiver.delete(receiver)
    }
  }
}
