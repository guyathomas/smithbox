<!-- Two parts with a bar between them to drag. The size is a share, so the parts keep their proportions with the window. -->
<script lang="ts">
  import { untrack, type Snippet } from 'svelte'
  import { drag } from './drag'

  interface Props {
    /** The share of the first part, from 0 to 1. */
    size?: number
    /** `row`: side by side. */
    direction?: 'row' | 'column'
    /** The least each part keeps, in rem. */
    min?: number
    label: string
    first: Snippet
    second: Snippet
    /** The bar was let go: the time to save the size. */
    onresized?: (size: number) => void
  }

  let { size = $bindable(0.5), direction = 'row', min = 6, label, first, second, onresized }: Props = $props()

  const initial = untrack(() => size)
  let box: HTMLDivElement
  let start = 0

  const whole = () => (direction === 'row' ? box.clientWidth : box.clientHeight)

  function set(share: number) {
    const least = (min * parseFloat(getComputedStyle(document.documentElement).fontSize)) / (whole() || 1)
    size = least > 0.5 ? 0.5 : Math.max(least, Math.min(share, 1 - least))
  }

  const dragging = drag({
    threshold: 1,
    cursor: untrack(() => direction) === 'row' ? 'col-resize' : 'row-resize',
    start: () => void (start = size),
    move: ({ dx, dy }) => set(start + (direction === 'row' ? dx : dy) / (whole() || 1)),
    end: () => onresized?.(size),
    cancel: () => (size = start),
  })

  function done(share: number) {
    set(share)
    onresized?.(size)
  }

  function key(event: KeyboardEvent) {
    const [less, more] = direction === 'row' ? ['ArrowLeft', 'ArrowRight'] : ['ArrowUp', 'ArrowDown']
    if (event.key === less) done(size - 0.02)
    else if (event.key === more) done(size + 0.02)
    else if (event.key === 'Home') done(0)
    else if (event.key === 'End') done(1)
    else return
    event.preventDefault()
    event.stopPropagation()
  }
</script>

<div class="split {direction}" bind:this={box}>
  <div class="part" style:flex-grow={size}>{@render first()}</div>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="bar"
    role="separator"
    tabindex="0"
    aria-label={label}
    aria-orientation={direction === 'row' ? 'vertical' : 'horizontal'}
    aria-valuenow={Math.round(size * 100)}
    onkeydown={key}
    ondblclick={() => done(initial)}
    {@attach dragging}
  ></div>
  <div class="part" style:flex-grow={1 - size}>{@render second()}</div>
</div>

<style>
  .split {
    display: flex;
    flex: 1;
    min-width: 0;
    min-height: 0;
    height: 100%;
  }

  .column {
    flex-direction: column;
  }

  .part {
    display: flex;
    flex: 1 1 0;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }

  .bar {
    flex: none;
    width: 5px;
    border: solid var(--ImGui_MainBg);
    border-width: 0 2px;
    background: var(--kit-line);
    cursor: col-resize;
    touch-action: none;
  }

  .column > .bar {
    width: auto;
    height: 5px;
    border-width: 2px 0;
    cursor: row-resize;
  }

  .bar:hover,
  .bar:focus-visible {
    outline: none;
    background: var(--kit-accent);
  }
</style>
