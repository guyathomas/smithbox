<!-- Columns whose borders can be dragged. It makes the rows itself from `count` and `cell`, or takes them as children: then
     each row is an element with the class `kit-table-row`, and its children are the cells. -->
<script lang="ts" module>
  export interface TableColumn {
    id: string
    label: string
    tip?: string
    /** Its share of the width at first. 1 when left out. */
    share?: number
  }

  export interface TableSort {
    /** Of a column. */
    id: string
    descending: boolean
  }
</script>

<script lang="ts">
  import type { Snippet } from 'svelte'
  import { drag } from './drag'
  import Icon from './Icon.svelte'
  import Rows from './Rows.svelte'
  import { tooltip } from './tooltip'

  interface Props {
    columns: TableColumn[]
    label: string
    /** The share of each column by id, for a panel that saves it. */
    shares?: Record<string, number>
    /** A border was let go. */
    onresized?: (shares: Record<string, number>) => void
    /** Without a row of titles. */
    bare?: boolean
    count?: number
    key?: (index: number) => string | number
    cell?: Snippet<[number, TableColumn]>
    /** Every row has this height in rem, and only those on screen are made. Left out: as high as they need, all of them. */
    rowHeight?: number
    /** How the rows are sorted. */
    sort?: TableSort
    /** With this, a click on a title sorts by that column, and another one the other way round. */
    onsort?: (sort: TableSort) => void
    children?: Snippet
  }

  let {
    columns,
    label,
    shares = $bindable({}),
    onresized,
    bare = false,
    count = 0,
    key = (index) => index,
    cell,
    rowHeight,
    sort,
    onsort,
    children,
  }: Props = $props()

  /** The least a column keeps, in pixels. */
  const LEAST = 32

  let box: HTMLDivElement
  const share = (column: TableColumn) => shares[column.id] ?? column.share ?? 1
  const total = $derived(columns.reduce((sum, column) => sum + share(column), 0))
  const template = $derived(columns.map((column) => `minmax(0, ${share(column)}fr)`).join(' '))
  const borders = $derived(
    columns
      .slice(0, -1)
      .map((_, at) => columns.slice(0, at + 1).reduce((sum, column) => sum + share(column), 0) / total),
  )

  /** Moves the border after a column; only its two neighbours change. */
  function set(at: number, start: Record<string, number>, by: number) {
    const [left, right] = [columns[at]!, columns[at + 1]!]
    const [a, b] = [start[left.id]!, start[right.id]!]
    const least = Math.min((LEAST / (box.clientWidth || 1)) * total, (a + b) / 2)
    const next = Math.max(least, Math.min(a + (by / (box.clientWidth || 1)) * total, a + b - least))
    shares = { ...start, [left.id]: next, [right.id]: a + b - next }
  }

  const now = () => ({ ...shares, ...Object.fromEntries(columns.map((column) => [column.id, share(column)])) })

  function border(at: number) {
    let start = {}
    return drag({
      threshold: 1,
      cursor: 'col-resize',
      start: () => void (start = now()),
      move: ({ dx }) => set(at, start, dx),
      end: () => onresized?.(shares),
      cancel: () => (shares = start),
    })
  }
  const dragging = $derived(columns.slice(1).map((_, at) => border(at)))

  function keys(event: KeyboardEvent, at: number) {
    const by = event.key === 'ArrowLeft' ? -12 : event.key === 'ArrowRight' ? 12 : 0
    if (!by) return
    event.preventDefault()
    event.stopPropagation()
    set(at, now(), by)
    onresized?.(shares)
  }
</script>

{#snippet line(index: number)}
  <div class="kit-table-row" role="row" aria-rowindex={index + 2}>
    {#each columns as column (column.id)}<div role="cell">{@render cell?.(index, column)}</div>{/each}
  </div>
{/snippet}

<div
  class="table"
  role="table"
  aria-label={label}
  aria-rowcount={count + 1}
  style:--kit-columns={template}
  bind:this={box}
>
  {#if !bare}
    <div class="kit-table-row head" role="row">
      {#each columns as column (column.id)}
        {#if onsort}
          {const sorted = $derived(sort?.id === column.id ? sort : undefined)}
          <div role="columnheader" aria-sort={sorted ? (sorted.descending ? 'descending' : 'ascending') : 'none'}>
            <button
              type="button"
              class="title kit-cut"
              onclick={() => onsort({ id: column.id, descending: !!sorted && !sorted.descending })}
              {@attach tooltip(column.tip)}
            >
              {column.label}
              {#if sorted}<Icon name={sorted.descending ? 'CaretDown' : 'CaretUp'} />{/if}
            </button>
          </div>
        {:else}
          <div role="columnheader" class="kit-cut" {@attach tooltip(column.tip)}>{column.label}</div>
        {/if}
      {/each}
    </div>
  {/if}
  {#if children}
    <div class="body" role="rowgroup">{@render children()}</div>
  {:else if rowHeight}
    <Rows {count} {key} {rowHeight} row={line} role="rowgroup" class="kit-table-rows" />
  {:else}
    <div class="body" role="rowgroup">
      {#each { length: count } as _, index (key(index))}{@render line(index)}{/each}
    </div>
  {/if}
  {#each borders as at, index (index)}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <div
      class="border"
      role="separator"
      tabindex="0"
      aria-orientation="vertical"
      aria-label={columns[index]?.label}
      aria-valuenow={Math.round(at * 100)}
      style:left="calc((100% - var(--kit-table-bar)) * {at})"
      onkeydown={(event) => keys(event, index)}
      {@attach dragging[index]}
    ></div>
  {/each}
</div>

<style>
  .title {
    display: block;
    width: 100%;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .table {
    /* The scroll bar is always there, so that titles and cells are in line */
    --kit-table-bar: 0.8rem;
    display: flex;
    position: relative;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border: 1px solid var(--kit-line);
    background: var(--ImGui_ChildBg);
  }

  .table :global(.kit-table-row) {
    display: grid;
    grid-template-columns: var(--kit-columns);
    align-items: center;
    min-height: var(--kit-row);
  }

  .table :global(.kit-table-row > *) {
    min-width: 0;
    padding: 0 0.4rem;
  }

  .table :global(.kit-table-row:not(.head):hover) {
    background: var(--kit-faint);
  }

  .head {
    flex: none;
    padding-right: var(--kit-table-bar);
    border-bottom: 1px solid var(--kit-line);
    background: var(--ImGui_MainBg);
    color: var(--kit-muted);
  }

  .body,
  .table :global(.kit-table-rows) {
    flex: 1;
    min-height: 0;
    overflow-x: hidden;
    overflow-y: scroll;
  }

  .border {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 7px;
    margin-left: -3px;
    background: linear-gradient(var(--kit-line) 0 0) center / 1px 100% no-repeat;
    cursor: col-resize;
    touch-action: none;
  }

  .border:hover,
  .border:focus-visible {
    outline: none;
    background: linear-gradient(var(--kit-accent) 0 0) center / 2px 100% no-repeat;
  }
</style>
