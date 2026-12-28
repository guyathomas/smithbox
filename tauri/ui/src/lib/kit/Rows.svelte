<!-- Rows of which only those on screen exist. It knows nothing of what is in them: VirtualList, Combo and
     Table build on it, and so can a list whose rows are in the page, such as the log. -->
<script lang="ts">
  import { tick, type Snippet } from 'svelte'
  import type { HTMLAttributes } from 'svelte/elements'
  import { RowHeights } from './row-heights.svelte'

  interface Props extends HTMLAttributes<HTMLDivElement> {
    count: number
    row: Snippet<[number]>
    /** So that a row that moves stays the same element. The index when left out. */
    key?: (index: number) => string | number
    /** Also made when they aren't on screen, such as the row with the field that is being edited. */
    keep?: readonly number[]
    /** In rem. */
    rowHeight?: number
    /** A new identity discards measurements when a list of wrapping rows changes order. */
    variable?: object
    /** Keep the cursor visible if it was on screen before the rows wrapped. */
    cursorIndex?: number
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
    variable,
    cursorIndex,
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

  const measured = $derived(variable && line ? new RowHeights(count, line) : undefined)
  const at = (y: number) => measured?.indexAt(y) ?? Math.floor(y / line)
  const offset = (index: number) => measured?.offset(index) ?? index * line
  const first = $derived(line ? Math.min(at(top), Math.max(0, count - 1)) : 0)
  const last = $derived(line ? Math.min(count, measured ? at(top + height) + 1 : Math.ceil((top + height) / line)) : 0)

  function measureLine(box: DOMRectReadOnly | undefined) {
    const size = box?.height ?? 0
    if (line === size || !size) return
    if (!line || !top || !count) {
      line = size
      return
    }
    // Compact mode and DPI scaling change the height of every row. Preserve
    // the first visible row and the fraction already scrolled past it.
    const anchor = first
    const part = (top - offset(anchor)) / (measured?.height(anchor) ?? line)
    const atEnd = top + height >= offset(count) - 1
    line = size
    top = Math.max(0, atEnd ? offset(count) - height : (anchor + part) * size)
    void tick().then(() => {
      if (element && line === size) element.scrollTop = top
    })
  }

  // Update the range once per frame. Changing it inside ResizeObserver can
  // mount another set of observed rows during the same notification.
  const watching = new Map<Element, number>()
  const pending = new Map<Element, number>()
  let observer: ResizeObserver | undefined
  let frame: number | undefined
  let previousHeight = 0
  $effect(() => {
    if (measured && height) frame ??= requestAnimationFrame(reflow)
  })

  function resized(entries: ResizeObserverEntry[]) {
    for (const entry of entries) pending.set(entry.target, entry.contentRect.height)
    frame ??= requestAnimationFrame(reflow)
  }

  function reflow() {
    frame = undefined
    const sizes = measured
    if (!sizes || !element) return pending.clear()
    // A split view can make every visible row wrap at once. Comparing a
    // column also narrows the names, even when the list itself hasn't resized.
    const before = previousHeight || height
    previousHeight = height
    const atEnd = top > 0 && top + before >= sizes.offset(count) - 1
    const cursor =
      cursorIndex !== undefined &&
      cursorIndex >= 0 &&
      cursorIndex < count &&
      sizes.offset(cursorIndex) >= top - 1 &&
      sizes.offset(cursorIndex) + Math.min(sizes.height(cursorIndex), before) <= top + before + 1
        ? cursorIndex
        : undefined
    const anchor = first
    let shift = 0
    for (const [node, size] of pending) {
      const index = watching.get(node)
      if (index === undefined || !node.isConnected) continue
      const change = sizes.measure(index, size)
      if (index < anchor) shift += change
    }
    pending.clear()
    let next = atEnd ? sizes.offset(count) - height : top + shift
    if (cursor !== undefined) {
      const start = sizes.offset(cursor)
      const end = start + Math.min(sizes.height(cursor), height)
      next = Math.min(start, Math.max(next, end - height))
    }
    if (Math.abs(next - top) < 0.5) return
    top = Math.max(0, next)
    void tick().then(() => {
      if (element && sizes === measured) element.scrollTop = top
    })
  }

  function measure(index: number, sizes: RowHeights) {
    return (node: HTMLElement) => {
      if (sizes !== measured) return
      watching.set(node, index)
      observer ??= new ResizeObserver(resized)
      observer.observe(node)
      return () => {
        observer?.unobserve(node)
        watching.delete(node)
        pending.delete(node)
        if (!watching.size && frame !== undefined) {
          cancelAnimationFrame(frame)
          frame = undefined
        }
      }
    }
  }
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
    const start = offset(index)
    const size = Math.min(measured?.height(index) ?? line, element.clientHeight)
    if (start >= element.scrollTop && start + size <= element.scrollTop + element.clientHeight) return
    const near = start + size >= element.scrollTop - line && start <= element.scrollTop + element.clientHeight + line
    if (near) element.scrollTop = start < element.scrollTop ? start : start + size - element.clientHeight
    else element.scrollTop = start - (element.clientHeight - size) / 2
    top = element.scrollTop
  }

  export function scrollToTop() {
    if (element) element.scrollTop = top = 0
  }

  /** How many rows fit on the screen. */
  export function pageSize(): number {
    if (measured) return Math.max(1, at(top + height) - first - 1)
    return line ? Math.max(1, Math.floor(height / line) - 1) : 1
  }

  /** The row at a height of the screen, and how far down in it, from 0 to 1. The index may be past the last row. */
  export function rowAt(y: number): { index: number; part: number } {
    if (!element || !line) return { index: 0, part: 0 }
    const position = y - element.getBoundingClientRect().top + element.scrollTop
    const index = at(position)
    const part = (position - offset(index)) / (measured?.height(index) ?? line)
    return { index: Math.max(0, index), part: Math.max(0, part) }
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
  <div class="measure" bind:contentRect={null, measureLine}></div>
  <div class="all" role="presentation" style:height="{offset(count)}px">
    {#each shown as { index, key } (key)}
      <div
        class={['row', { variable: !!measured }]}
        role="presentation"
        style:top="{offset(index)}px"
        {@attach measured ? measure(index, measured) : undefined}
      >
        {@render row(index)}
      </div>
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

  .row.variable {
    height: auto;
    min-height: var(--row);
  }

  /* The message under a field covers the next row */
  .row:has(:global(.kit-message)) {
    z-index: 1;
  }

  .row :global(.kit-message) {
    background: var(--ImGui_PopupBg);
  }
</style>
