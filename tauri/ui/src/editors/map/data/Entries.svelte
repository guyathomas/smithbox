<script lang="ts">
  import { tick } from 'svelte'
  import { resource } from '$lib/api'
  import {
    Button,
    Checkbox,
    ContextMenu,
    EmptyState,
    ErrorPanel,
    SearchField,
    TextField,
    VanillaMark,
    tooltip,
    type MenuItem,
  } from '$lib/kit'
  import type { DataClass, DataRow, DataTable } from '../../../bindings/ed-map/data'
  import { actionsOf, deleteObjects, type Actions } from '../ui/actions'
  import { editItems, orderItems } from '../ui/menus'
  import ToMap from '../ui/ToMap.svelte'
  import { copyText, run, useMaps } from '../ui/shared.svelte'
  import Paging from '../../maptools/query/Paging.svelte'
  import Columns from './Columns.svelte'
  import { caption as c, changed } from './table'

  let { map, type, create, focus }: { map: number; type: DataClass; create: boolean; focus: number | null } = $props()
  const { api, view, shared } = useMaps()
  let text = $state('')
  let exact = $state(false)
  let issues = $state(false)
  let modified = $state(false)
  let direction = $state(false)
  let sort = $state('')
  let start = $state(0)
  let follow = $derived(focus)
  let editingColumns = $state(false)
  let toMap = $state<'duplicate' | 'move'>()
  const actions = actionsOf(
    api,
    () => view.view,
    (how) => (toMap = how),
  )
  $effect(() => run(shared.readClipboard(api)))
  let container = $state<HTMLDivElement>()
  let anchor: number | undefined
  const size = 60
  const table = resource(
    () =>
      api.call('map/data/table', {
        view: view.view,
        map,
        class: type,
        text,
        exact,
        issues,
        changed: modified,
        sort,
        descending: direction,
        start,
        count: size,
        follow,
      }),
    { outdated: (event) => changed(event, api.id, view.view) },
  )
  const data = $derived(table.value)
  const selected = $derived(new Set(data?.selected))

  function filter() {
    start = 0
    follow = null
  }
  function page(at: number) {
    start = at
    follow = null
    if (container) container.scrollTop = 0
  }
  function order(field: string) {
    if (sort !== field) {
      sort = field
      direction = false
    } else if (direction) {
      sort = ''
      direction = false
    } else direction = true
    filter()
  }
  function select(event: MouseEvent, index: number, rows: DataRow[]) {
    const row = rows[index]
    if (row?.object == null) return
    const toggle = event.ctrlKey || event.metaKey
    const at = event.shiftKey ? rows.findIndex((other) => other.object === anchor) : -1
    let objects = [row.object]
    if (at !== -1) {
      objects = rows.slice(Math.min(at, index), Math.max(at, index) + 1).flatMap((r) => r.object ?? [])
      if (index < at) objects.reverse()
    } else anchor = row.object
    run(api.call('map/select', { view: view.view, objects, mode: toggle ? (at === -1 ? 'Toggle' : 'Add') : 'Replace' }))
  }
  function focusField(object: number, column: number) {
    const input = container?.querySelector<HTMLInputElement>(`[data-id="${object}"] [data-column="${column}"] input`)
    input?.focus()
    input?.select()
  }

  function menu(row: DataRow, table: DataTable): MenuItem[] {
    const object = row.object
    if (object == null) return [{ label: c('CopyName'), onselect: () => copyText(row.name) }]
    // A right click outside the selection targets just that row. Keep the same objects if
    // selection changes before an action runs, including during a reference confirmation.
    const included = table.selected.includes(object)
    const objects = included ? table.selected : [object]
    if (!included) run(api.call('map/select', { view: view.view, objects, mode: 'Replace' }))
    const act: Actions = {
      ...actions,
      copy: () =>
        run(
          api.call('map/object/copy', { objects }).then((clipboard) => {
            shared.clipboard = clipboard
          }),
        ),
      remove: () => run(deleteObjects(api, objects)),
      reorder: (direction) => run(api.call('map/object/reorder', { objects, direction })),
      duplicate: () => run(api.call('map/object/duplicate', { objects, map: null, node: null, group: false })),
      toMap: (how) =>
        run(
          api.call('map/select', { view: view.view, objects, mode: 'Replace' }).then(() => {
            toMap = how
          }),
        ),
    }
    const fields = table.columns.flatMap((label, i) =>
      row.cells[i]?.editable ? [{ label, onselect: () => focusField(object, i) }] : [],
    )
    const orders = ['Part', 'Region', 'Event'].includes(type.kind) ? orderItems(act, false) : []
    return [
      { label: c('CopyName'), onselect: () => copyText(row.name) },
      { label: c('CopyId'), disabled: !row.entityId, onselect: () => copyText(row.entityId ?? '') },
      { label: c('EditField'), disabled: !fields.length, items: fields },
      { label: c('SelectUsers'), onselect: () => run(shared.select(api, view.view, object)) },
      {
        label: c('Revert', row.name),
        disabled: row.status !== 'Modified',
        onselect: () => run(api.call('map/vanilla/revert', { objects: [object], paths: null })),
      },
      ...(type.kind === 'Models'
        ? []
        : ['-' as const, ...orders, ...editItems(act, false, shared.clipboard, { map, name: undefined })]),
    ]
  }
  function target(data: DataTable, object: number, i: number) {
    return {
      view: view.view,
      map,
      objects: selected.has(object) ? data.selected : [object],
      path: data.columns[i] ?? '',
    }
  }
  function add() {
    run(api.call('map/object/create', { map, kind: type.kind, class: type.name, fields: [], at: null }))
  }
  $effect(() => {
    const id = follow
    if (id != null && data?.rows.some((r) => r.object === id))
      void tick().then(() => container?.querySelector('[data-id="' + id + '"]')?.scrollIntoView({ block: 'nearest' }))
  })
</script>

{#snippet heading(label: string, field: string)}
  <th aria-sort={sort === field ? (direction ? 'descending' : 'ascending') : 'none'}>
    <button aria-label={c('Sort', label)} onclick={() => order(field)}>
      {label}{sort === field ? (direction ? ' ↓' : ' ↑') : ''}
    </button>
  </th>
{/snippet}

<div class="entries">
  <div class="bar">
    <strong>{type.name}</strong>
    <span>{c('Entries', data?.total ?? 0)}</span>
    {#if create}<Button onclick={add}>{c('New', type.name)}</Button>{/if}
    <Button disabled={!data?.key} onclick={() => (editingColumns = true)}>{c('Columns')}</Button>
  </div>
  <div class="bar">
    <div class="filter">
      <SearchField
        label={c('Find')}
        value={text}
        onfilter={(v) => {
          text = v
          filter()
        }}
      />
    </div>
    <Checkbox
      checked={exact}
      onchange={(v) => {
        exact = v
        filter()
      }}
    >
      {c('Exact')}
    </Checkbox>
    <Checkbox
      checked={issues}
      onchange={(v) => {
        issues = v
        filter()
      }}
    >
      {c('Issues')}
    </Checkbox>
    <Checkbox
      checked={modified}
      onchange={(v) => {
        modified = v
        filter()
      }}
    >
      {c('Changed')}
    </Checkbox>
  </div>
  {#if selected.size > 1}<p>{c('Bulk', selected.size, type.name)}</p>{/if}
  {#if table.error}
    <ErrorPanel error={table.error} onretry={table.refresh} />
  {:else if data}
    <div class="scroll" bind:this={container}>
      <table aria-label={type.name}>
        <thead>
          <tr>
            <th>
              <button
                aria-label={c('Original')}
                onclick={() => {
                  sort = ''
                  direction = false
                  filter()
                }}
              >
                #
              </button>
            </th>
            {@render heading(c('Name'), '#name')}
            {@render heading(c('Issues'), '#issues')}
            {@render heading(c('Used'), '#used')}
            {#each data.columns as path, i (i)}{@render heading(path, path)}{/each}
            {@render heading(c('Alias'), '#alias')}
          </tr>
        </thead>
        <tbody>
          {#each data.rows as row, index (row.object ?? row.index)}
            {const object = $derived(row.object)}
            <tr class={{ selected: object !== null && selected.has(object) }} data-id={object}>
              <td class="index">{row.index}</td>
              <th scope="row">
                <ContextMenu label={row.name} items={() => menu(row, data)}>
                  {#if object === null}
                    <span {@attach tooltip(c('ListOnly'))}>{row.name}</span>
                  {:else}
                    <button
                      aria-pressed={selected.has(object)}
                      onclick={(e) => select(e, index, data.rows)}
                      ondblclick={() => run(shared.select(api, view.view, object))}
                    >
                      <VanillaMark status={row.status}>{row.name}</VanillaMark>
                    </button>
                  {/if}
                </ContextMenu>
              </th>
              <td class={{ error: row.error }}>
                {#if row.issues.length}<span {@attach tooltip(row.issues.join('\n'))}>⚠ {row.issues.length}</span>{/if}
              </td>
              <td>{object === null ? '' : row.usedBy}</td>
              {#each row.cells as cell, i (data.columns[i] + '-' + i)}
                <td class="field" data-column={i}>
                  {#if cell.editable && object !== null}
                    <TextField
                      label={c('Edit', data.columns[i], row.name)}
                      value={cell.value}
                      target={target(data, object, i)}
                      oncommit={(text, snapshot) => api.call('map/data/set', { ...snapshot, text })}
                    />
                  {:else}{cell.value}{/if}
                </td>
              {/each}
              <td>{row.alias}</td>
            </tr>
          {/each}
        </tbody>
      </table>
      {#if !data.rows.length}<EmptyState title={c('NoRows')} />{/if}
    </div>
    <Paging bind:start={() => data.start, page} count={data.total} {size} />
    {#if editingColumns}<Columns table={data} bind:open={editingColumns} />{/if}
  {/if}
</div>

{#if toMap}<ToMap how={toMap} onclose={() => (toMap = undefined)} />{/if}

<style>
  .entries {
    display: flex;
    height: 100%;
    flex-direction: column;
    gap: 0.35rem;
    padding: 0.4rem;
    box-sizing: border-box;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    flex-wrap: wrap;
  }
  .bar span,
  .index {
    color: var(--kit-muted);
  }
  .bar span {
    margin-right: auto;
  }
  .filter {
    flex: 1;
    min-width: 9rem;
  }
  .scroll {
    flex: 1;
    overflow: auto;
    scroll-padding-top: 2.2rem;
  }
  p {
    margin: 0;
    color: var(--kit-accent);
  }
  table {
    width: 100%;
    border-spacing: 0;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  thead {
    position: sticky;
    top: 0;
    background: var(--kit-control);
    z-index: 1;
  }
  td,
  th {
    padding: 0.2rem 0.35rem;
    text-align: left;
    font-weight: normal;
    border-bottom: 1px solid var(--kit-line);
  }
  button {
    background: none;
    color: inherit;
    border: 0;
    font: inherit;
    width: 100%;
    text-align: left;
    cursor: pointer;
    padding: 0.2rem;
  }
  button:hover {
    color: var(--kit-accent);
  }
  .field {
    min-width: 8.5rem;
    max-width: 24rem;
  }
  tbody tr:hover {
    background: var(--kit-faint);
  }
  tr.selected,
  tr.selected:hover {
    background: color-mix(in srgb, var(--kit-accent) 19%, transparent);
  }
  .error {
    color: var(--kit-error);
  }
</style>
