<!-- IDs to click on. There can be thousands, of which only those on screen are made. -->
<script lang="ts">
  import { Button, Table } from '$lib/kit'

  interface Props {
    title: string
    ids: number[]
    onselect: (id: number) => void
  }

  let { title, ids, onselect }: Props = $props()
</script>

{#snippet cell(at: number)}
  <Button plain onclick={() => onselect(ids[at] ?? 0)}>{ids[at]}</Button>
{/snippet}

{#if ids.length}
  <p>{title}</p>
  <div class="ids" style:height="{Math.min(ids.length, 10) * 1.8 + 0.4}rem">
    <Table bare label={title} columns={[{ id: 'id', label: title }]} count={ids.length} {cell} rowHeight={1.8} />
  </div>
{/if}

<style>
  p {
    margin: 0;
    color: var(--kit-muted);
  }

  .ids {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
</style>
