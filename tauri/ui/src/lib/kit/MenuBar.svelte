<!-- The menus along the top of a window. With one open, the pointer and the left and right arrows go to the others. -->
<script lang="ts">
  import type { MenuItem } from './menu'
  import MenuList from './MenuList.svelte'
  import Popup from './Popup.svelte'

  interface Props {
    menus: { label: string; items: MenuItem[] | (() => MenuItem[]) }[]
    label: string
  }

  let { menus, label }: Props = $props()

  let open = $state<number>()
  let current = $state(0)
  const titles: HTMLElement[] = $state([])

  const go = (index: number) => {
    current = (index + menus.length) % menus.length
    titles[current]?.focus()
    if (open !== undefined) open = current
  }

  function key(event: KeyboardEvent, index: number) {
    if (event.key === 'ArrowRight') go(index + 1)
    else if (event.key === 'ArrowLeft') go(index - 1)
    else if (['ArrowDown', 'Enter', ' '].includes(event.key)) open = index
    else return
    event.preventDefault()
    event.stopPropagation()
  }
</script>

<div class="bar" role="menubar" aria-label={label}>
  {#each menus as menu, index (index)}
    <div
      class="title"
      role="menuitem"
      aria-haspopup="menu"
      aria-expanded={open === index}
      tabindex={current === index ? 0 : -1}
      bind:this={titles[index]}
      onmousedown={(event) => event.preventDefault()}
      onpointerdown={(event) => {
        if (event.button !== 0) return
        current = index
        // By hand, as the click would take the focus from the menu again
        event.currentTarget.focus()
        open = open === index ? undefined : index
      }}
      onpointerenter={() => open !== undefined && open !== index && go(index)}
      onkeydown={(event) => key(event, index)}
    >
      {menu.label}
    </div>
  {/each}
  {#if open !== undefined && menus[open]}
    {const menu = $derived(menus[open]!)}
    {#key open}
      <Popup bind:open={() => true, () => (open = undefined)} anchor={titles[open]}>
        <MenuList
          items={typeof menu.items === 'function' ? menu.items() : menu.items}
          label={menu.label}
          onclose={() => (open = undefined)}
          onside={(direction) => go(current + direction)}
        />
      </Popup>
    {/key}
  {/if}
</div>

<style>
  .bar {
    display: flex;
    background: var(--ImGui_MenuBarBg);
  }

  .title {
    padding: 0.2rem 0.6rem;
    white-space: nowrap;
  }

  .title:hover,
  .title[aria-expanded='true'] {
    background: var(--ImGui_Selection_Hover);
  }
</style>
