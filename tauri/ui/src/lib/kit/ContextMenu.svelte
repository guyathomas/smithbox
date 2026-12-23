<!-- The menu of whatever is inside, by a right click, Shift+F10 or the menu key. A field that is being typed in keeps the
     menu of the system. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { isTextEntry } from './focus'
  import type { MenuItem } from './menu'
  import MenuList from './MenuList.svelte'
  import { pointAnchor, type Anchor } from './place'
  import Popup from './Popup.svelte'

  interface Props {
    /** Asked when the menu opens. An empty one opens nothing. */
    items: (event: MouseEvent) => MenuItem[]
    label: string
    children: Snippet
  }

  let { items, label, children }: Props = $props()

  let open = $state(false)
  let entries = $state.raw<MenuItem[]>([])
  let anchor = $state.raw<Anchor>()

  function show(event: MouseEvent) {
    const target = event.target as Element
    if (isTextEntry(target) && target === document.activeElement) return
    event.preventDefault()
    event.stopPropagation()
    entries = items(event)
    const box = target.getBoundingClientRect()
    anchor = event.button === 2 && (event.clientX || event.clientY) ? pointAnchor(event.clientX, event.clientY) : box
    open = entries.length > 0
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="area" oncontextmenu={show}>{@render children()}</div>
<Popup bind:open {anchor}>
  <MenuList items={entries} {label} onclose={() => (open = false)} />
</Popup>

<style>
  .area {
    display: contents;
  }
</style>
