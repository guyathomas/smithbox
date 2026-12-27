<!-- A list or a grid of things of which one can be picked. Only those on screen exist. -->
<script lang="ts" generics="T">
  import type { Snippet } from 'svelte'
  import { Rows } from '$lib/kit'
  import { newId } from '$lib/kit/focus'

  interface Props {
    items: readonly T[]
    id: (item: T) => string
    label: string
    cell: Snippet<[T]>
    selected?: string
    onselect: (item: T) => void
    /** Enter or a double click. */
    onactivate?: (item: T) => void
    columns?: number
    /** In rem. */
    rowHeight?: number
    /** The items on screen, `last` not included. */
    onrange?: (first: number, last: number) => void
    width?: number
  }

  let {
    items,
    id,
    label,
    cell,
    selected,
    onselect,
    onactivate,
    columns = 1,
    rowHeight,
    onrange,
    width = $bindable(0),
  }: Props = $props()

  const prefix = newId('cells')
  let rows = $state<Rows>()
  let element = $state<HTMLDivElement>()

  const at = $derived(selected === undefined ? -1 : items.findIndex((item) => id(item) === selected))
  const lines = $derived(Math.ceil(items.length / columns))

  function key(event: KeyboardEvent) {
    if (event.ctrlKey || event.altKey || event.metaKey || !items.length) return
    const page = (rows?.pageSize() ?? 1) * columns
    const steps: Record<string, number> = {
      ArrowUp: -columns,
      ArrowDown: columns,
      PageUp: -page,
      PageDown: page,
      Home: -items.length,
      End: items.length,
      ...(columns > 1 && { ArrowLeft: -1, ArrowRight: 1 }),
    }
    const step = steps[event.key]
    if (event.key === 'Enter' && at >= 0) onactivate?.(items[at]!)
    else if (step === undefined) return
    else {
      const next = at < 0 ? 0 : Math.min(items.length - 1, Math.max(0, at + step))
      if (next !== at) onselect(items[next]!)
      rows?.scrollTo(Math.floor(next / columns))
    }
    event.preventDefault()
  }

  export function scrollToTop() {
    rows?.scrollToTop()
  }
</script>

<div class="cells" bind:clientWidth={width}>
  <Rows
    bind:this={rows}
    bind:element
    count={lines}
    {rowHeight}
    role="listbox"
    aria-label={label}
    aria-activedescendant={at >= 0 ? `${prefix}-${at}` : undefined}
    tabindex={0}
    onkeydown={key}
    onrange={(first, last) => onrange?.(first * columns, Math.min(last * columns, items.length))}
  >
    {#snippet row(line)}
      <div class="line" role="presentation" style:--columns={columns}>
        {#each items.slice(line * columns, (line + 1) * columns) as item, place (id(item))}
          {const index = $derived(line * columns + place)}
          <!-- The list has the focus and its keys -->
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <div
            id="{prefix}-{index}"
            class={['cell', { selected: index === at }]}
            role="option"
            tabindex="-1"
            aria-selected={index === at}
            aria-posinset={index + 1}
            aria-setsize={items.length}
            onclick={() => {
              // A cell that has the focus takes it away when it is scrolled off
              element?.focus()
              onselect(item)
            }}
            ondblclick={() => onactivate?.(item)}
          >
            {@render cell(item)}
          </div>
        {/each}
      </div>
    {/snippet}
  </Rows>
</div>

<style>
  .cells {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 8rem;
    border: 1px solid var(--kit-line);
    background: var(--ImGui_ChildBg);
  }

  .cells :global(.rows) {
    flex: 1;
  }

  .cells :global(.rows:focus-visible) {
    outline-offset: -1px;
  }

  .line {
    display: grid;
    grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
    height: 100%;
  }

  .cell {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-width: 0;
    padding: 0 0.4rem;
    white-space: nowrap;
    outline: none;
  }

  .cell:hover {
    background: var(--ImGui_Selection_Hover);
  }

  .selected,
  .selected:hover {
    background: var(--ImGui_Selection);
  }
</style>
