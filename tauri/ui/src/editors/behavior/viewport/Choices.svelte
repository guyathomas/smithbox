<script lang="ts">
  import { Rows } from '$lib/kit'
  interface Props {
    items: readonly { id: string; alias: string }[]
    chosen?: string | null
    disabled?: boolean
    select: (id: string) => void
  }
  const { items, chosen, disabled = false, select }: Props = $props()
</script>

<div class="choices">
  <Rows count={items.length} key={(i) => items[i]?.id ?? i}>
    {#snippet row(i)}
      {const item = $derived(items[i]!)}
      <button aria-pressed={item.id.toLowerCase() === chosen?.toLowerCase()} {disabled} onclick={() => select(item.id)}>
        {item.id}
        {#if item.alias}<span>{item.alias}</span>{/if}
      </button>
    {/snippet}
  </Rows>
</div>

<style>
  .choices {
    display: flex;
    flex: 1;
    height: 100%;
    min-height: 0;
    border: 1px solid var(--kit-line);
    box-sizing: border-box;
  }
  .choices :global(.rows) {
    flex: 1;
  }
  button {
    font: inherit;
    width: 100%;
    height: 100%;
    text-align: left;
    display: flex;
    align-items: center;
    gap: 0.5rem;
    white-space: nowrap;
    overflow: hidden;
    background: transparent;
    color: inherit;
    border: 0;
    padding: 0 0.45rem;
    cursor: pointer;
  }
  button:disabled {
    opacity: 0.6;
    cursor: default;
  }
  button:enabled:hover {
    background: var(--ImGui_Selection_Hover);
  }
  button[aria-pressed='true'] {
    background: var(--ImGui_Selection);
  }
  span {
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--kit-muted);
  }
</style>
