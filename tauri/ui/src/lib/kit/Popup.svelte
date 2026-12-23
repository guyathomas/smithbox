<!-- A box above everything, beside an anchor. It closes on Escape and on a press elsewhere, and gives the focus back to where
     it was. -->
<script lang="ts">
  import { onDestroy, untrack, type Snippet } from 'svelte'
  import type { HTMLAttributes } from 'svelte/elements'
  import { finishEdits } from './edit.svelte'
  import { place, type Anchor, type Side } from './place'

  interface Props extends Omit<HTMLAttributes<HTMLDivElement>, 'onclose'> {
    open: boolean
    /** An element, or a place on the screen. */
    anchor: HTMLElement | Anchor | undefined
    side?: Side
    /** At least as wide as the anchor. */
    match?: boolean
    onclose?: (reason: 'escape' | 'away' | 'closed') => void
    children: Snippet
  }

  let {
    open = $bindable(),
    anchor,
    side = 'below',
    match = false,
    onclose,
    children,
    class: extra = '',
    ...rest
  }: Props = $props()

  let box = $state<HTMLDivElement>()
  let before: Element | null = null
  let reason: 'escape' | 'away' | 'closed' = 'closed'

  const rect = () => (anchor instanceof HTMLElement ? anchor.getBoundingClientRect() : anchor)

  function arrange() {
    const at = rect()
    if (!box || !at) return
    if (match) box.style.minWidth = `${at.right - at.left}px`
    place(box, at, side)
  }

  $effect.pre(() => {
    // Before the content is made, as it may take the focus
    if (open) before = untrack(() => document.activeElement)
  })

  $effect(() => {
    if (!open || !box) return
    const popup = box
    popup.showPopover()
    untrack(arrange)
    const sizes = new ResizeObserver(() => arrange())
    sizes.observe(popup)
    const press = (event: Event) => {
      const at = event.target as Node
      if (popup.contains(at) || (anchor instanceof HTMLElement && anchor.contains(at))) return
      close('away')
    }
    document.addEventListener('pointerdown', press, true)
    window.addEventListener('resize', arrange)
    const scrolled = (event: Event) => {
      if (!popup.contains(event.target as Node)) arrange()
    }
    document.addEventListener('scroll', scrolled, true)
    return () => {
      sizes.disconnect()
      document.removeEventListener('pointerdown', press, true)
      window.removeEventListener('resize', arrange)
      document.removeEventListener('scroll', scrolled, true)
    }
  })

  function close(why: typeof reason) {
    reason = why
    // While what listens is still there
    finishEdits()
    giveBack()
    open = false
    onclose?.(why)
  }

  function giveBack() {
    const inside = !document.activeElement || document.activeElement === document.body || holdsFocus()
    if (inside && before instanceof HTMLElement && before.isConnected) before.focus({ preventScroll: true })
    before = null
  }

  const holdsFocus = () => !!box?.contains(document.activeElement)

  // Closed by its owner, or removed with it: the content still has the focus when this runs
  $effect.pre(() => {
    if (!open && untrack(() => before)) untrack(giveBack)
  })
  onDestroy(() => {
    if (before) giveBack()
  })

  function key(event: KeyboardEvent) {
    if (event.key !== 'Escape' || event.isComposing || event.keyCode === 229) return
    event.preventDefault()
    event.stopPropagation()
    close('escape')
  }
</script>

{#if open}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    {...rest}
    class={['kit-popup', extra]}
    popover="manual"
    tabindex="-1"
    data-focus-home
    bind:this={box}
    onkeydown={key}
  >
    {@render children()}
  </div>
{/if}
