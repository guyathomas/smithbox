<!-- Rows of one height, of which only those on screen exist. It knows nothing of what is in them: VirtualList, Combo and
     Table build on it, and so can a list whose rows are in the page, such as the log. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import type { HTMLAttributes } from 'svelte/elements'

  interface Props extends HTMLAttributes<HTMLDivElement> {
    count: number
    row: Snippet<[number]>
    /** So that a row that moves stays the same element. The index when left out. */
    key?: (index: number) => string | number
    /** Also made when they aren't on screen, such as the row with the field that is being edited. */
    keep?: readonly number[]
    /** In rem. */
    rowHeight?: number
    /** The rows on screen, `last` not included. */
    onrange?: (first: number, last: number) => void
    element?: HTMLDivElement
  }

  let {
    count,
    row,
    key = (index) => index,
    keep = [],
    rowHeight,
    onrange,
    element = $bindable(),
    class: extra = '',
    ...rest
  }: Props = $props()

  /** More than what is on screen, above and below. */
  const SPARE = 6

  let top = $state(0)
  let height = $state(0)
  let line = $state(0)

  const first = $derived(line ? Math.min(Math.floor(top / line), Math.max(0, count - 1)) : 0)
  const last = $derived(line ? Math.min(count, Math.ceil((top + height) / line)) : 0)
  const shown = $derived.by(() => {
    if (!line) return []
    const from = Math.max(0, first - SPARE)
    const to = Math.min(count, last + SPARE)
    const indexes = Array.from({ length: Math.max(0, to - from) }, (_, at) => from + at)
    for (const index of keep) if (index >= 0 && index < count && (index < from || index >= to)) indexes.push(index)
    // Two rows of one object, as in a list with favourites on top, must not get the same key
    const seen = new Map<string | number, number>()
    return indexes.map((index) => {
      const own = key(index)
      const times = seen.get(own) ?? 0
      seen.set(own, times + 1)
      return { index, key: times ? `${own}#${times}` : own }
    })
  })

  $effect(() => {
    if (line) onrange?.(first, last)
  })

  /** Scrolls no further than it has to. A row that is far away lands in the middle, as in the C# program. */
  export function scrollTo(index: number) {
    if (!element || !line) return
    const start = index * line
    if (start >= element.scrollTop && start + line <= element.scrollTop + element.clientHeight) return
    const near = start + line >= element.scrollTop - line && start <= element.scrollTop + element.clientHeight + line
    if (near) element.scrollTop = start < element.scrollTop ? start : start + line - element.clientHeight
    else element.scrollTop = start - (element.clientHeight - line) / 2
    top = element.scrollTop
  }

  export function scrollToTop() {
    if (element) element.scrollTop = top = 0
  }

  /** How many rows fit on the screen. */
  export function pageSize(): number {
    return line ? Math.max(1, Math.floor(height / line) - 1) : 1
  }

  /** The row at a height of the screen, and how far down in it, from 0 to 1. The index may be past the last row. */
  export function rowAt(y: number): { index: number; part: number } {
    if (!element || !line) return { index: 0, part: 0 }
    const at = (y - element.getBoundingClientRect().top + element.scrollTop) / line
    return { index: Math.max(0, Math.floor(at)), part: at - Math.floor(at) }
  }
</script>

<div
  {...rest}
  class={['rows', extra]}
  style:--row={rowHeight ? `${rowHeight}rem` : undefined}
  bind:this={element}
  bind:clientHeight={height}
  onscroll={(event) => (top = event.currentTarget.scrollTop)}
>
  <!-- Measures the row, which changes with the UI scale -->
  <div class="measure" bind:contentRect={null, (box: DOMRectReadOnly | undefined) => (line = box?.height ?? 0)}></div>
  <div class="all" role="presentation" style:height="{count * line}px">
    {#each shown as { index, key } (key)}
      <div class="row" role="presentation" style:top="{index * line}px">{@render row(index)}</div>
    {/each}
  </div>
</div>

<style>
  .rows {
    --row: var(--kit-row);
    position: relative;
    overflow: auto;
    min-height: 0;
    /* A row that is put in above must not move what is seen; the list decides that */
    overflow-anchor: none;
  }

  .measure {
    position: absolute;
    visibility: hidden;
    width: 0;
    height: var(--row);
  }

  .all {
    position: relative;
  }

  .row {
    position: absolute;
    left: 0;
    right: 0;
    height: var(--row);
    contain: layout style;
  }

  /* The message under a field covers the next row */
  .row:has(:global(.kit-message)) {
    z-index: 1;
  }

  .row :global(.kit-message) {
    background: var(--ImGui_PopupBg);
  }
</style>
