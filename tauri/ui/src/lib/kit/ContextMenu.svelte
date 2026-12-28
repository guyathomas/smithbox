<!-- The menu of whatever is inside, by a right click, Shift+F10 or the menu key. A field that has the focus keeps the menu of
     the system. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { isTextEntry } from './focus'
  import { menuKey, type MenuItem } from './menu'
  import MenuList from './MenuList.svelte'
  import { pointAnchor, type Anchor } from './place'
  import Popup from './Popup.svelte'

  interface Props {
    /** Asked when the menu opens. An empty one opens nothing. */
    items: (event: MouseEvent) => MenuItem[]
    label: string
    /** Close an open menu when its owner changes, without remounting the children. */
    resetKey?: string
    /** The keys open this menu also in a field: what is in the menu of the system has keys of its own. */
    fields?: boolean
    children: Snippet
  }

  let { items, label, resetKey, fields = false, children }: Props = $props()

  let open = $state(false)
  let entries = $state.raw<MenuItem[]>([])
  let anchor = $state.raw<Anchor>()

  $effect.pre(() => {
    void resetKey
    open = false
  })

  function show(event: MouseEvent) {
    const target = event.target as Element
    const isByKey = event.button !== 2
    if (isTextEntry(target) && target === document.activeElement && !(fields && isByKey)) return
    event.preventDefault()
    event.stopPropagation()
    entries = items(event)
    const box = target.getBoundingClientRect()
    anchor = !isByKey && (event.clientX || event.clientY) ? pointAnchor(event.clientX, event.clientY) : box
    open = entries.length > 0
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="area" oncontextmenu={show} onkeydown={menuKey}>{@render children()}</div>
<Popup bind:open {anchor}>
  <MenuList items={entries} {label} onclose={() => (open = false)} />
</Popup>

<style>
  .area {
    display: contents;
  }
</style>
