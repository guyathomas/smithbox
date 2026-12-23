<!-- Pages of which one is there. Left and right change the page, Delete closes one that can be closed. -->
<script lang="ts" module>
  import type { IconName } from './icons'

  export interface Tab {
    id: string
    label: string
    icon?: IconName
    tip?: string
    /** A dot, for unsaved changes. */
    marked?: boolean
    closable?: boolean
  }
</script>

<script lang="ts">
  import type { Snippet } from 'svelte'
  import { t } from './backend.svelte'
  import { newId } from './focus'
  import Icon from './Icon.svelte'
  import { tooltip } from './tooltip'

  interface Props {
    tabs: Tab[]
    selected: string
    label: string
    onselect?: (id: string) => void
    onclose?: (id: string) => void
    /** The page. It is made when its tab is chosen and gone when another one is. */
    children?: Snippet<[string]>
    /** After the tabs, such as a HelpButton. */
    end?: Snippet
  }

  let { tabs, selected = $bindable(), label, onselect, onclose, children, end }: Props = $props()

  const id = newId('tabs')
  let bar: HTMLDivElement
  // The one that was open may be gone
  const current = $derived(tabs.find((tab) => tab.id === selected) ?? tabs[0])

  function choose(tab: Tab | undefined, focus = false) {
    if (!tab) return
    if (tab.id !== selected) {
      selected = tab.id
      onselect?.(tab.id)
    }
    const element = bar.children[tabs.indexOf(tab)] as HTMLElement | undefined
    if (focus) element?.focus()
    element?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  }

  function key(event: KeyboardEvent) {
    const at = tabs.findIndex((tab) => tab === current)
    if (event.ctrlKey || event.altKey || event.metaKey) return
    if (event.key === 'ArrowRight') choose(tabs[(at + 1) % tabs.length], true)
    else if (event.key === 'ArrowLeft') choose(tabs[(at - 1 + tabs.length) % tabs.length], true)
    else if (event.key === 'Home') choose(tabs[0], true)
    else if (event.key === 'End') choose(tabs.at(-1), true)
    else if (event.key === 'Delete' && current?.closable) onclose?.(current.id)
    else return
    event.preventDefault()
    event.stopPropagation()
  }
</script>

<div class="tabs">
  <div class="top">
    <!-- svelte-ignore a11y_interactive_supports_focus -->
    <div class="bar" role="tablist" aria-label={label} bind:this={bar} onkeydown={key}>
      {#each tabs as tab, index (tab.id)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <div
          class="tab"
          role="tab"
          id="{id}-{index}"
          aria-selected={tab === current}
          aria-controls="{id}-page"
          tabindex={tab === current ? 0 : -1}
          onclick={() => choose(tab)}
          onauxclick={(event) => event.button === 1 && tab.closable && onclose?.(tab.id)}
          {@attach tooltip(tab.tip)}
        >
          {#if tab.icon}<Icon name={tab.icon} />{/if}
          <span>{tab.label}</span>
          {#if tab.marked}<span class="mark" role="img" aria-label={t('KIT_Unsaved')}></span>{/if}
          {#if tab.closable}
            <button
              type="button"
              tabindex="-1"
              aria-hidden="true"
              onclick={(event) => (event.stopPropagation(), onclose?.(tab.id))}
            >
              <Icon name="Times" />
            </button>
          {/if}
        </div>
      {/each}
    </div>
    {#if end}{@render end()}{/if}
  </div>
  {#if children && current}
    <div class="page" role="tabpanel" id="{id}-page" aria-labelledby="{id}-{tabs.indexOf(current)}">
      {#key current.id}{@render children(current.id)}{/key}
    </div>
  {/if}
</div>

<style>
  .tabs {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }

  .top {
    display: flex;
    align-items: center;
    border-bottom: 1px solid var(--kit-accent);
  }

  .bar {
    display: flex;
    flex: 1;
    min-width: 0;
    overflow-x: auto;
    scrollbar-width: none;
  }

  .tab {
    display: flex;
    flex: none;
    align-items: center;
    gap: 0.4rem;
    height: 1.75rem;
    padding: 0 0.7rem;
    background: var(--ImGui_Tab);
    white-space: nowrap;
  }

  .tab:hover {
    background: color-mix(in srgb, var(--ImGui_Tab_Hover) 45%, var(--ImGui_Tab));
  }

  .tab[aria-selected='true'] {
    background: var(--ImGui_UnfocusedTab_Active);
    box-shadow: inset 0 2px var(--kit-accent);
  }

  .tab:focus-visible {
    outline-offset: -2px;
  }

  .mark {
    width: 0.4rem;
    height: 0.4rem;
    border-radius: 50%;
    background: currentColor;
  }

  button {
    margin: 0 -0.4rem 0 0;
    padding: 0.1rem;
    border: 0;
    background: none;
    color: var(--kit-muted);
    font-size: 0.8rem;
  }

  button:hover {
    color: var(--kit-text);
  }

  .page {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    overflow: auto;
  }
</style>
