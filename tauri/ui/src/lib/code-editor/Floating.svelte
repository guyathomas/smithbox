<!-- A box above everything that stays beside a place in the text. Unlike the kit's Popup it never takes the keyboard, and
     closing it applies nothing. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import type { HTMLAttributes } from 'svelte/elements'
  import type { Anchor } from '$lib/kit'
  import { place } from '$lib/kit/place'

  interface Props extends HTMLAttributes<HTMLDivElement> {
    /** Asked again whenever something has moved. */
    anchor: () => Anchor | undefined
    children: Snippet
  }

  let { anchor, children, class: extra, ...rest }: Props = $props()

  function show(box: HTMLElement) {
    box.showPopover()
    const sizes = new ResizeObserver(() => arrange(box))
    sizes.observe(box)
    const moved = (event: Event) => {
      if (!(event.target instanceof Node && box.contains(event.target))) arrange(box)
    }
    window.addEventListener('resize', moved)
    document.addEventListener('scroll', moved, true)
    return () => {
      sizes.disconnect()
      window.removeEventListener('resize', moved)
      document.removeEventListener('scroll', moved, true)
    }
  }

  function arrange(box: HTMLElement) {
    const at = anchor()
    if (at) place(box, at, 'below')
  }
</script>

<!-- The first asks for a new place whenever the anchor is another one, the second shows the box -->
<div {...rest} class={['kit-popup', extra]} popover="manual" {@attach show} {@attach arrange}>
  {@render children()}
</div>
