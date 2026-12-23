<!-- The suggestions under the word. The text keeps the keyboard. -->
<script lang="ts">
  import { ROWS, type Completion } from './completion.svelte'
  import Floating from './Floating.svelte'
  import type { CompletionKind } from './types'

  let { completion, id }: { completion: Completion; id: string } = $props()

  const item = $derived(completion.items[completion.index])
  const colour: Partial<Record<CompletionKind, string>> = {
    method: 'function',
    function: 'function',
    constant: 'constant',
    keyword: 'keyword',
    builtin: 'builtin',
  }

  let list = $state<HTMLElement>()
  /** Where the chosen row was seen, from the top of the list. */
  let seen = 0

  const chosen = () => list?.children[completion.index] as HTMLElement | undefined
  const note = () => {
    const row = chosen()
    if (list && row) seen = row.offsetTop - list.scrollTop
  }

  $effect(() => {
    void completion.items
    const row = chosen()
    if (!list || !row) return
    // Rows that come in above it don't move it
    list.scrollTop = row.offsetTop - seen
    row.scrollIntoView({ block: 'nearest' })
    note()
  })
</script>

<Floating class="code-completion" anchor={completion.anchor}>
  <div class="list" role="listbox" {id} style:--rows={ROWS} bind:this={list} onscroll={note}>
    {#each completion.items as { label, kind }, index (label)}
      <!-- The keys are in the text -->
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div
        id="{id}-{index}"
        class={['item', 'kit-cut', colour[kind] && `code-${colour[kind]}`]}
        role="option"
        tabindex="-1"
        aria-selected={index === completion.index}
        style:color={colour[kind] && `var(--ImGui_Code_${colour[kind][0]!.toUpperCase()}${colour[kind].slice(1)})`}
        onmousedown={(event) => event.preventDefault()}
        onclick={() => completion.accept(index)}
      >
        {label}
      </div>
    {/each}
  </div>
  {#if item?.detail}<div class="detail">{item.detail}</div>{/if}
</Floating>

<style>
  .list {
    position: relative;
    min-width: 14rem;
    max-width: 36rem;
    max-height: calc(var(--rows) * var(--kit-row));
    overflow: hidden auto;
    font-family: var(--kit-mono);
  }

  .item {
    height: var(--kit-row);
    padding: 0 0.6rem;
    line-height: var(--kit-row);
  }

  .item:hover {
    background: var(--ImGui_Selection_Hover);
  }

  .item[aria-selected='true'] {
    background: var(--ImGui_Selection);
  }

  .detail {
    /* As wide as the list, however long it is */
    width: 0;
    min-width: 100%;
    max-height: 12rem;
    padding: 0.3rem 0.6rem;
    border-top: 1px solid var(--kit-line);
    overflow: auto;
    color: var(--kit-muted);
    font-family: var(--kit-mono);
    font-size: var(--kit-small);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
