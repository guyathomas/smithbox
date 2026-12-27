<!-- The rows of a file as a table, edited where they are. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { useProject, type Event, type ListRow } from '$lib/api'
  import { Table, VirtualList, type MenuItem, type TableColumn } from '$lib/kit'
  import { useView } from '$lib/shell'
  import { isOf } from '../ui/shared.svelte'

  interface Props {
    source: string
    args: Record<string, unknown>
    label: string
    columns: TableColumn[]
    /** Elements with the class `cell`, one for each column. */
    cells: Snippet<[ListRow]>
    empty: Snippet
    menu: (row: ListRow) => MenuItem[]
  }

  let { source, args, label, columns, cells, empty, menu }: Props = $props()

  const api = useProject()
  const view = useView()

  const outdated = (event: Event) =>
    isOf(event, api.id, view.view) || (event.kind === 'doc-changed' && event.project === api.id) ? 'list' : undefined
</script>

<div class="table">
  <Table {columns} {label}>
    <VirtualList {source} {args} {label} rowHeight={1.9} menu={(row) => (row ? menu(row) : [])} {outdated} {empty}>
      {#snippet row(row)}
        <div class="kit-table-row line">{@render cells(row)}</div>
      {/snippet}
    </VirtualList>
  </Table>
</div>

<style>
  .table {
    display: flex;
    flex: 1 0 16rem;
    min-width: 0;
    min-height: 0;
  }

  /* The list scrolls, not the table around it. Its bar is always there, in line with the titles */
  .table :global(.body) {
    display: flex;
    overflow: hidden;
  }

  .table :global(.kit-list) {
    overflow-x: hidden;
    overflow-y: scroll;
  }

  /* As wide as the titles: the list leaves some room at both sides */
  .line {
    flex: 1;
    min-width: 0;
    margin: 0 -0.4rem;
  }

  .line :global(.cell) {
    display: flex;
    min-width: 0;
    align-items: center;
    padding: 0 0.3rem;
  }

  .line :global(.cell .kit-button) {
    min-width: 0;
  }

  .line :global(.invalid) {
    color: var(--ImGui_Invalid_Text_Color);
  }

  .line :global(.muted) {
    color: var(--kit-muted);
  }
</style>
