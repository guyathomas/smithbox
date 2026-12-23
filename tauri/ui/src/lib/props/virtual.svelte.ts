/** Rows of different heights, of which only those on screen exist. The kit's `Rows` is for rows of one height. */
import { untrack } from 'svelte'
import type { Attachment } from 'svelte/attachments'
import {
  defaultRangeExtractor,
  elementScroll,
  measureElement,
  observeElementOffset,
  observeElementRect,
  Virtualizer,
} from '@tanstack/virtual-core'

export interface VirtualOptions {
  keys: readonly string[]
  /** What scrolls. */
  scroller: HTMLElement | undefined
  /** The height of a row before it was measured, in pixels. */
  height: number
  /** Also made when they aren't on screen, such as the row with the field that is being edited. */
  keep: readonly string[]
}

export function virtualRows(options: () => VirtualOptions) {
  let version = $state(0)

  const all = () => {
    const { keys, scroller, height, keep } = options()
    return {
      count: keys.length,
      getItemKey: (index: number) => keys[index] ?? index,
      getScrollElement: () => scroller ?? null,
      estimateSize: () => height,
      overscan: 8,
      rangeExtractor: (range: Parameters<typeof defaultRangeExtractor>[0]) => {
        const kept = keep.map((key) => keys.indexOf(key)).filter((index) => index >= 0)
        return [...new Set([...defaultRangeExtractor(range), ...kept])].sort((a, b) => a - b)
      },
      observeElementRect,
      observeElementOffset,
      scrollToFn: elementScroll,
      measureElement,
      onChange: () => untrack(() => version++),
    }
  }
  const virtualizer = new Virtualizer<HTMLElement, HTMLElement, string | number>(untrack(all))

  const shown = $derived.by(() => {
    void version
    virtualizer.setOptions(all())
    return { items: virtualizer.getVirtualItems(), height: virtualizer.getTotalSize() }
  })

  $effect(() => virtualizer._didMount())
  $effect(() => {
    void options()
    untrack(() => virtualizer._willUpdate())
  })

  /** For each row, which also needs its `data-index`. */
  const row: Attachment<HTMLElement> = (element) => {
    untrack(() => virtualizer.measureElement(element))
    return () => untrack(() => virtualizer.measureElement(null))
  }

  return {
    get items() {
      return shown.items
    },
    get height() {
      return shown.height
    },
    row,
    scrollTo: (index: number) => virtualizer.scrollToIndex(index, { align: 'auto' }),
  }
}
