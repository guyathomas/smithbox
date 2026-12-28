<!-- What is seen of an editor: the find bar, the text, and what opens over it. Everything in here counts as inside. -->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte'
  import { look } from '$lib/kit'
  import { newId } from '$lib/kit/focus'
  import { menuKey } from '$lib/kit/menu'
  import MenuList from '$lib/kit/MenuList.svelte'
  import CompletionList from './CompletionList.svelte'
  import type { Core, Given } from './core.svelte'
  import FindBar from './FindBar.svelte'
  import Floating from './Floating.svelte'
  import HoverTip from './HoverTip.svelte'
  import { followSettings, settings } from './settings.svelte'

  interface Props {
    core: Core
    given: Given
    class?: string
  }

  let { core, given, class: extra }: Props = $props()

  const list = newId('completion')
  let place: HTMLElement

  onDestroy(followSettings())

  $effect(() => {
    const now = { ...given }
    void Object.values(settings)
    untrack(() => core.configure(now))
  })

  $effect(() => {
    // The size of the letters is another one
    void [look.Interface_UI_Scale, look.Interface_Font_Size]
    untrack(() => core.view.requestMeasure())
  })

  // The keyboard stays in the text, so it has to say what is chosen in the list
  $effect(() => {
    const text = core.view.contentDOM
    const { completion } = core
    if (!completion?.shown) return
    text.setAttribute('aria-controls', list)
    text.setAttribute('aria-activedescendant', `${list}-${completion.index}`)
    return () => {
      text.removeAttribute('aria-controls')
      text.removeAttribute('aria-activedescendant')
    }
  })

  /** A press beside the menu closes it. The capture phase is before the press moves the keyboard. */
  function away(menu: HTMLElement) {
    const press = (event: Event) => {
      if (!menu.contains(event.target as Node)) core.closeMenu()
    }
    document.addEventListener('pointerdown', press, true)
    return () => document.removeEventListener('pointerdown', press, true)
  }

  function key(event: KeyboardEvent) {
    if (!core.menu) return menuKey(event)
    if (event.key !== 'Escape') return
    event.preventDefault()
    event.stopPropagation()
    core.closeMenu()
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class={['surface', extra]}
  tabindex="-1"
  {@attach (root) => core.attach(root, place)}
  onfocusin={core.onfocusin}
  onfocusout={core.onfocusout}
  onmousemove={core.onmousemove}
  onmouseleave={core.onmouseleave}
  oncontextmenu={core.oncontextmenu}
  onkeydown={key}
>
  {#if core.finder.open}<FindBar finder={core.finder} readonly={given.readonly} />{/if}
  <div class="text" bind:this={place}></div>
  {#if core.completion?.shown}<CompletionList completion={core.completion} id={list} />{/if}
  {#if core.hover?.shown}<HoverTip hover={core.hover} shown={core.hover.shown} />{/if}
  {#if core.menu}
    {const { anchor, items } = $derived(core.menu)}
    <Floating anchor={() => anchor} {@attach away}>
      <MenuList {items} label={given.label} onclose={core.closeMenu} />
    </Floating>
  {/if}
</div>

<style>
  .surface {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    height: 100%;
    outline: none;
    background: var(--ImGui_ChildBg);
  }

  .text {
    flex: 1;
    min-width: 0;
    /* Three lines, also when the bar takes the room */
    min-height: 4rem;
    overflow: hidden;
  }
</style>
