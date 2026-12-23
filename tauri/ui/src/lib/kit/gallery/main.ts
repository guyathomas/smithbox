/** Every component of the kit on one page, with made-up data and without Rust. */
import { mount } from 'svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { startKit } from '..'
import { fakeLists, type FakeRow } from '../testing'
import { texts } from './assets'
import Gallery from './Gallery.svelte'

const words = [
  'Wanderer',
  'Knight',
  'Sorcerer',
  'Hound',
  'Troll',
  'Merchant',
  'Giant Crab',
  'Soldier of the old kingdom',
]
const status = ['Unchanged', 'Unchanged', 'Modified', 'Unchanged', 'Added'] as const

const npcs: FakeRow[] = Array.from({ length: 100_000 }, (_, at) => ({
  id: at + 1,
  cells: [String(10_000 + at * 10), words[at % words.length]!],
  vanilla: status[at % 7] ?? 'Unchanged',
}))

const folders = new Set([1, 2])
const tree = (): FakeRow[] => {
  const rows: FakeRow[] = []
  for (const [at, name] of ['chr', 'map', 'parts'].entries()) {
    const open = folders.has(at + 1)
    rows.push({ id: at + 1, cells: [name], open })
    if (!open) continue
    for (let file = 0; file < 6; file++) {
      rows.push({ id: (at + 1) * 100 + file, depth: 1, cells: [`${name}_${file}000.dcx`, words[file]!] })
    }
  }
  return rows
}

const handlers: Record<string, unknown> = {
  'settings/theme': () => ({ name: '', colors: {} }),
  'settings/localization': () => ({ language: 'English', texts }),
  'settings/get': () => ({}),
  'platform/write-clipboard': () => null,
}
const mock = mockBackend(handlers as MockHandlers)
const lists = fakeLists({ npcs, tree: tree() }, mock.emit)
mock.use(lists.handlers)

function toggle(id: number, open: boolean) {
  if (open) folders.add(id)
  else folders.delete(id)
  lists.rows.tree = tree()
  lists.changed(mock)
}

void startKit().then(() => mount(Gallery, { target: document.getElementById('app')!, props: { toggle } }))
