/** For component tests: properties as a provider in Rust would keep them, without its checks of the types. */
import { ApiError, type Cell, type HistoryId, type PropertyEdit, type PropertyRow, type Widget } from '$lib/api'
import type { Mock, MockHandlers } from '$lib/api/mock'

/** What may be left out has a default. Give `value` or `cells`. */
export type FakeRow = Partial<Omit<PropertyRow, 'cells'>> & {
  path: string
  widget: Widget
  value?: string[]
  cells?: Partial<Cell>[]
}

export interface FakeProps {
  handlers: MockHandlers
  /** The rows of each object by its id. After changing them call `changed`. */
  objects: Record<number, FakeRow[]>
  /** Every edit, live value and cancel, in order. */
  sent: { command: string; objects: number[]; edit?: PropertyEdit; history: HistoryId }[]
  /** Throws to refuse an edit. */
  check: (edit: PropertyEdit) => void
  changed(mock: Mock): void
}

export const refusal = (message: string) => new ApiError({ code: 'Invalid', message, details: null })

const cell = (cell: Partial<Cell>): Cell => ({ text: [], mixed: false, differs: false, conflict: false, ...cell })

export function fakeRow({ value = [], ...row }: FakeRow): PropertyRow {
  const { path } = row
  return {
    name: path,
    label: path,
    help: '',
    depth: 0,
    readOnly: false,
    children: 0,
    decorations: [],
    ...row,
    cells: (row.cells ?? [{ text: value }]).map(cell),
  }
}

export function fakeProps(
  objects: FakeProps['objects'],
  columns: { label: string; kind: 'Edited' | 'Vanilla' | 'Other' | 'Compared' }[] = [{ label: '', kind: 'Edited' }],
): FakeProps {
  let version = 1
  let mock: Mock | undefined
  const text = (id: number, path: string) => objects[id]?.find((row) => row.path === path)
  const changed = () => {
    version++
    const cause = { kind: 'Edit', history: { editor: 'test', view: 0 } } as const
    mock?.emit({ kind: 'doc-changed', project: 1, cause, version, docs: [7], ids: 'All' })
  }
  const run =
    (command: string) => (args: { target: { objects: number[] }; history: HistoryId; edit: PropertyEdit }) => {
      fake.sent.push({ command, objects: args.target.objects, edit: args.edit, history: args.history })
      fake.check(args.edit)
      const { edit } = args
      for (const id of args.target.objects) {
        const row = text(id, edit.path)
        if (row && edit.kind === 'Set') {
          row.value = edit.text.map((part, at) => part ?? row.value?.[at] ?? '')
          if (row.cells) row.cells[0] = { ...row.cells[0], text: row.value }
        }
      }
      changed()
      return null
    }
  const fake: FakeProps = {
    objects,
    sent: [],
    check: () => {},
    changed(sender) {
      mock = sender
      changed()
    },
    handlers: {
      'props/rows': ({ target, open }) => {
        const [first, ...others] = target.objects.map((id) => objects[id])
        if (!first) throw new ApiError({ code: 'NotFound', message: 'gone', details: null })
        // Only what is in an open group
        let closed = Infinity
        const rows = first.map(fakeRow).filter((row) => {
          if (row.depth > closed) return false
          closed = row.children > 0 && !open.includes(row.path) ? row.depth : Infinity
          return true
        })
        for (const row of rows) {
          const differs = (other: FakeRow[] | undefined) =>
            String(other?.find(({ path }) => path === row.path)?.value) !== String(row.cells[0]?.text)
          if (others.some(differs)) row.cells[0]!.mixed = true
        }
        return { rows, columns, version, docs: [7] }
      },
      'props/edit': run('edit'),
      'props/live': run('live'),
      'props/options': ({ name }) => ['1', '2', '3'].map((value) => ({ value, label: `${name} ${value}` })),
      'live/cancel': (history) => {
        fake.sent.push({ command: 'cancel', objects: [], history })
        return null
      },
      'references/choices': () => ({ choices: [{ value: '12', label: '12: Smoke', help: '' }], count: 1 }),
      'references/search': ({ id }) => `esd/select/all/t${id}`,
      'platform/write-clipboard': () => null,
    },
  }
  return fake
}
