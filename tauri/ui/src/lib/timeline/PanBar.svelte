<!-- What is seen of everything, to drag. Empty when everything is seen. -->
<script lang="ts">
  import { drag, t, tooltip } from '$lib/kit'
  import { isAll, type Span, type View } from './axis'

  interface Props {
    view: View
    extent: Span
    /** Moves the view so that it begins there. */
    onpan: (start: number) => void
  }

  let { view, extent, onpan }: Props = $props()

  let bar: HTMLDivElement
  const all = $derived(extent.end - extent.start)
  const share = (at: number) => `${(100 * (at - extent.start)) / all}%`

  /** From the start of the view to where it was taken hold of. */
  let grip = 0
  const timeAt = (x: number) => {
    const { left, width } = bar.getBoundingClientRect()
    return extent.start + ((x - left) / (width || 1)) * all
  }

  const dragging = drag({
    threshold: 1,
    start({ clientX }) {
      const at = timeAt(clientX)
      grip = at - view.start
      if (grip >= 0 && grip <= view.span) return
      grip = view.span / 2
      onpan(at - grip)
    },
    move: ({ x }) => onpan(timeAt(x) - grip),
  })
</script>

<!-- The wheel and the middle button do the same on the timeline -->
<div class="bar" bind:this={bar} aria-hidden="true" {@attach dragging}>
  {#if !isAll(view, extent)}
    <div
      class="thumb"
      style:left={share(view.start)}
      style:width="{(100 * view.span) / all}%"
      {@attach tooltip(t('ANIM_Timeline_Pan_TT'))}
    ></div>
  {/if}
</div>

<style>
  .bar {
    position: relative;
    height: 100%;
    background: var(--ImGui_ScrollbarBg);
    touch-action: none;
  }

  .thumb {
    position: absolute;
    top: 0;
    bottom: 0;
    min-width: 0.6rem;
    border: 2px solid var(--ImGui_ScrollbarBg);
    background: var(--ImGui_ScrollbarGrab);
  }

  .thumb:hover {
    background: var(--ImGui_ScrollbarGrab_Hover);
  }

  .thumb:active {
    background: var(--ImGui_ScrollbarGrab_Active);
  }
</style>
