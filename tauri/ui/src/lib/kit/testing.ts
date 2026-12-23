/** For component tests: lists as Rust would keep them, over rows in the page. */
import type { Event, ListRow, ProjectId } from '$lib/api'
import type { Mock, MockHandlers } from '$lib/api/mock'
import { ApiError } from '$lib/api'
import type { SelectRows } from '../../bindings/sb-contract/list'

/** Everything but the id may be left out. */
export type FakeRow = Partial<ListRow> & { id: number; cells: string[] }

export interface FakeLists {
  /** The answers for `mockBackend`. */
  handlers: MockHandlers
  /** The rows of a source. After changing them call `changed`. */
  rows: Record<string, FakeRow[]>
  selected: Set<number>
  active: number | null
  /** The documents behind every list. */
  doc: number
  /** Sends the event of a changed document. */
  changed(mock: Mock): void
}

const PROJECT: ProjectId = 1

/** `args` with a text `filter` keeps the rows whose first cell contains it. */
export function fakeLists(sources: Record<string, FakeRow[]>, emit: (event: Event) => void = () => {}): FakeLists {
  let nextList = 1000
  let version = 1
  const open = new Map<number, { source: string; args: unknown; rows: FakeRow[]; version: number }>()

  const find = (list: number) => {
    const found = open.get(list)
    if (!found) throw new ApiError({ code: 'NotFound', message: 'The list is closed', details: null })
    return found
  }
  const build = (list: number, source: string, args: unknown) => {
    const all = fake.rows[source]
    if (!all) throw new ApiError({ code: 'NotFound', message: `There is no list "${source}"`, details: null })
    const filter = ((args as { filter?: string } | null)?.filter ?? '').toLowerCase()
    const rows = all.filter((row) => row.cells[0]!.toLowerCase().includes(filter))
    open.set(list, { source, args, rows, version: ++version })
    return { list, version, count: rows.length, docs: [fake.doc] }
  }
  const ids = (list: number, rows: SelectRows): number[] => {
    const all = find(list)
      .rows.filter((row) => !row.heading)
      .map((row) => row.id)
    if (rows.kind === 'All') return all
    if (rows.kind === 'Nothing') return []
    if (rows.kind === 'One') return [rows.id]
    const [from, to] = [all.indexOf(rows.from), all.indexOf(rows.to)]
    return all.slice(Math.min(from, to), Math.max(from, to) + 1)
  }

  const fake: FakeLists = {
    rows: sources,
    selected: new Set(),
    active: null,
    doc: 1,
    changed(mock) {
      const cause = { kind: 'Replace' } as const
      mock.emit({ kind: 'doc-changed', project: PROJECT, cause, version: ++version, docs: [fake.doc], ids: 'All' })
    },
    handlers: {
      'list/open': ({ source, args }) => build(nextList++, source, args),
      'list/refresh': ({ list, args }) => build(list, find(list).source, args ?? find(list).args),
      'list/close': ({ list }) => {
        open.delete(list)
        return null
      },
      'list/window': ({ list, first, count }) => {
        const { rows, version } = find(list)
        const shown = rows.slice(first, first + count).map((row) => ({
          vanilla: 'None' as const,
          depth: 0,
          open: null,
          heading: false,
          ...row,
          selected: fake.selected.has(row.id),
          active: fake.active === row.id,
        }))
        return { list, version, count: rows.length, first: Math.min(first, rows.length), rows: shown }
      },
      'list/index': ({ list, id }) => {
        const at = find(list).rows.findIndex((row) => row.id === id)
        return at < 0 ? null : at
      },
      'list/find': ({ list, text, from }) => {
        const { rows } = find(list)
        for (let step = 0; step < rows.length; step++) {
          const at = (from + step) % rows.length
          if (rows[at]!.cells[0]!.toLowerCase().startsWith(text.toLowerCase())) return at
        }
        return null
      },
      'list/select': ({ list, rows, mode }) => {
        const chosen = ids(list, rows)
        if (mode === 'Replace') fake.selected = new Set(chosen)
        else {
          for (const id of chosen) {
            if (mode === 'Toggle' && fake.selected.has(id)) fake.selected.delete(id)
            else fake.selected.add(id)
          }
        }
        fake.active = rows.kind === 'One' ? rows.id : rows.kind === 'Range' ? rows.to : null
        emit({ kind: 'view-changed', project: PROJECT, editor: 'test', view: 0, change: 'Selection' })
        return null
      },
    },
  }
  return fake
}
