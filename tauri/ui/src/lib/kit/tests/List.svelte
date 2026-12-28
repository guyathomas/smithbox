<script lang="ts">
  import type { ComponentProps } from 'svelte'
  import { ProjectScope, type ListRow } from '$lib/api'
  import { TextField, VirtualList } from '..'

  let {
    edits = false,
    oncommit,
    ...props
  }: Omit<ComponentProps<typeof VirtualList>, 'label'> & {
    /** A field in each row. */
    edits?: boolean
    oncommit?: (text: string, id: number) => void
  } = $props()

  let list: VirtualList
  export const reveal = (id: number) => list.reveal(id)
</script>

{#snippet wrapped(row: ListRow)}
  <span style="min-width: 0; overflow-wrap: anywhere">{row.cells.join(' ')}</span>
{/snippet}

{#snippet field(row: ListRow)}
  {row.cells[0]}
  <TextField value={row.cells[1] ?? ''} target={row.id} label="Name of {row.id}" {oncommit} />
{/snippet}

<ProjectScope project={1}>
  <div style="display: flex; height: 300px; width: 400px">
    <VirtualList {...props} row={edits ? field : props.wrap ? wrapped : props.row} label="Rows" bind:this={list} />
  </div>
</ProjectScope>
