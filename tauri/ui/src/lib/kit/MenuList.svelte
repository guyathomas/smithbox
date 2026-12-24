<!-- The entries of a menu, in whatever holds them: Menu, ContextMenu and MenuBar. -->
<script lang="ts">
  import { onMount, tick } from 'svelte'
  import Icon from './Icon.svelte'
  import { isAction, type MenuAction, type MenuItem } from './menu'
  import MenuList from './MenuList.svelte'
  import Popup from './Popup.svelte'
  import { tooltip } from './tooltip'

  interface Props {
    items: MenuItem[]
    label: string
    /** Close the whole menu. */
    onclose: () => void
    /** Left or Right with nothing to open or close here. */
    onside?: (direction: 1 | -1) => void
    /** The one that begins with the focus. */
    begin?: 'first' | 'last'
  }

  let { items, label, onclose, onside, begin = 'first' }: Props = $props()

  let box: HTMLDivElement
  let opened = $state<number>()
  let openedAt = $state<HTMLElement>()
  let timer: ReturnType<typeof setTimeout> | undefined

  const entries = () => [...box.querySelectorAll<HTMLElement>(':scope > [data-entry]')]
  const fields = () => [
    ...box.querySelectorAll<HTMLElement>(':scope > .fields :is(input, button, textarea, [tabindex="0"])'),
  ]
  const spaced = $derived(items.some((item) => isAction(item) && (item.icon || item.checked !== undefined)))

  onMount(() => {
    // After the popup is shown; before, nothing in it can have the focus
    void tick().then(() => (entries().at(begin === 'first' ? 0 : -1) ?? fields()[0])?.focus())
    return () => clearTimeout(timer)
  })

  function open(index: number, element: HTMLElement) {
    opened = index
    openedAt = element
  }

  async function run(item: MenuAction, index: number, element: HTMLElement) {
    if (item.disabled) return
    if (item.items) return open(index, element)
    if (item.checked !== undefined) return item.onselect?.()
    onclose()
    // The focus is back where it was, so that the entry may move it
    await tick()
    item.onselect?.()
  }

  function hover(item: MenuItem, index: number, element: HTMLElement) {
    // What is written in a field stays there
    if (isAction(item)) element.focus({ preventScroll: true })
    clearTimeout(timer)
    timer = setTimeout(() => {
      if (isAction(item) && item.items && !item.disabled) open(index, element)
      else opened = undefined
    }, 180)
  }

  function key(event: KeyboardEvent) {
    const all = entries()
    const at = all.indexOf(document.activeElement as HTMLElement)
    if (at < 0) {
      const inside = fields()
      const end = event.shiftKey ? inside[0] : inside.at(-1)
      // Else from a field, or from a menu inside this one, which has handled it
      if (event.key !== 'Tab' || document.activeElement !== end) return
      event.preventDefault()
      event.stopPropagation()
      return onclose()
    }
    const element = all[at]!
    const index = Number(element.dataset.entry)
    const item = items[index] as MenuAction
    const go = (to: number) => all[(to + all.length) % all.length]?.focus()
    switch (event.key) {
      case 'ArrowDown':
        go(at + 1)
        break
      case 'ArrowUp':
        go(at - 1)
        break
      case 'Home':
        go(0)
        break
      case 'End':
        go(-1)
        break
      case 'ArrowRight':
        if (item.items && !item.disabled) open(index, element)
        else onside?.(1)
        break
      case 'ArrowLeft':
        onside?.(-1)
        break
      case 'Enter':
      case ' ':
        void run(item, index, element)
        break
      case 'Tab': {
        const inside = fields()
        if (!inside.length) onclose()
        else inside.at(event.shiftKey ? -1 : 0)!.focus()
        break
      }
      default: {
        if (event.key.length !== 1 || event.ctrlKey || event.altKey || event.metaKey) return
        const letter = event.key.toLowerCase()
        const named = (entry: HTMLElement) =>
          (items[Number(entry.dataset.entry)] as MenuAction).label.toLowerCase().startsWith(letter)
        ;[...all.slice(at + 1), ...all.slice(0, at + 1)].find(named)?.focus()
      }
    }
    event.preventDefault()
    event.stopPropagation()
  }
</script>

<!-- The entries have the focus -->
<!-- svelte-ignore a11y_interactive_supports_focus -->
<div class="menu" role="menu" aria-label={label} bind:this={box} onkeydown={key}>
  {#each items as item, index (index)}
    {#if item === '-'}
      <div class="line" role="separator"></div>
    {:else if 'fields' in item}
      <div class="fields" role="group" onpointerenter={(event) => hover(item, index, event.currentTarget)}>
        {@render item.fields()}
      </div>
    {:else if !isAction(item)}
      <div class="heading">{item.heading}</div>
    {:else}
      {const why = $derived(typeof item.disabled === 'string' ? item.disabled : '')}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <!-- svelte-ignore a11y_role_supports_aria_props_implicit -->
      <div
        class={['entry', { danger: item.danger, open: opened === index }]}
        data-entry={index}
        role={item.checked === undefined ? 'menuitem' : 'menuitemcheckbox'}
        aria-checked={item.checked}
        aria-disabled={item.disabled ? 'true' : undefined}
        aria-haspopup={item.items ? 'menu' : undefined}
        aria-expanded={item.items ? opened === index : undefined}
        tabindex="-1"
        onclick={(event) => void run(item, index, event.currentTarget)}
        onpointerenter={(event) => hover(item, index, event.currentTarget)}
        {@attach tooltip([item.tip, why].filter(Boolean).join('\n\n') || undefined)}
      >
        {#if spaced}
          <span class="icon">
            {#if item.checked}<Icon name="Check" />{:else if item.icon}<Icon name={item.icon} />{/if}
          </span>
        {/if}
        <span class="label">{item.label}</span>
        {#if item.shortcut}<span class="shortcut">{item.shortcut}</span>{/if}
        {#if item.items}<Icon name="CaretRight" />{/if}
      </div>
    {/if}
  {/each}
  {#if opened !== undefined}
    {const inner = $derived(items[opened])}
    <!-- Each entry's menu is a new one, with nothing open in it -->
    {#key opened}{#if inner && isAction(inner) && inner.items}
        <Popup bind:open={() => true, () => (opened = undefined)} anchor={openedAt} side="right">
          <MenuList
            items={inner.items}
            label={inner.label}
            {onclose}
            onside={(direction) => {
              if (direction === 1) return onside?.(1)
              const back = openedAt
              opened = undefined
              back?.focus()
            }}
          />
        </Popup>
      {/if}{/key}
  {/if}
</div>

<style>
  .menu {
    min-width: 11rem;
    padding: 0.2rem 0;
  }

  .line {
    height: 1px;
    margin: 0.2rem 0;
    background: var(--kit-line);
  }

  .fields {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    padding: 0.35rem 0.7rem;
  }

  .heading {
    padding: 0.25rem 0.8rem 0.1rem;
    color: var(--kit-muted);
    font-size: var(--kit-small);
  }

  .entry {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    height: 1.65rem;
    padding: 0 0.7rem;
    outline: none;
    white-space: nowrap;
  }

  .entry:focus,
  .open {
    background: var(--ImGui_Selection);
  }

  .entry[aria-disabled] {
    color: color-mix(in srgb, var(--kit-text) 40%, transparent);
  }

  .entry[aria-disabled]:focus {
    background: var(--ImGui_Selection_Hover);
  }

  .danger:not([aria-disabled]) {
    color: var(--kit-error);
  }

  .icon {
    flex: none;
    width: 1.1rem;
  }

  .label {
    flex: 1;
  }

  .shortcut {
    margin-left: 1.5rem;
    color: var(--kit-muted);
    font-size: var(--kit-small);
  }
</style>
