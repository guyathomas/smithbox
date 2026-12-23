<!-- A text beside the pointer: a tooltip, or what a drag would do. -->
<script lang="ts">
  let { text, x, y }: { text: string; x: number; y: number } = $props()

  let box = $state<HTMLDivElement>()

  $effect(() => {
    // Above everything, and not cut off by the panel
    box?.showPopover()
  })

  $effect(() => {
    if (!box || !text) return
    const { width, height } = box.getBoundingClientRect()
    const below = y + 20
    box.style.left = `${Math.max(4, Math.min(x + 14, innerWidth - width - 4))}px`
    box.style.top = `${below + height + 4 > innerHeight ? Math.max(4, y - height - 8) : below}px`
  })
</script>

<div class="kit-popup hint" role="tooltip" popover="manual" bind:this={box}>{text}</div>

<style>
  .hint {
    max-width: 32rem;
    padding: 0.3rem 0.5rem;
    white-space: pre-wrap;
    pointer-events: none;
  }
</style>
