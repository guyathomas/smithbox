<!-- A box with a filter and a list to choose from: a command to add, or the state that a transition goes to. -->
<script lang="ts" module>
  export interface Pick {
    /** Unique in the list. */
    id: string
    label: string
    tip?: string
    /** Said in a muted colour. */
    dim?: boolean
    onpick: () => void
  }
</script>

<script lang="ts">
  import { Popup, t, tooltip, type Anchor } from '$lib/kit'
  import { isMatch } from './format'

  interface Props {
    title: string
    placeholder?: string
    picks: Pick[]
    /** The one that is chosen now. */
    chosen?: string
    anchor: Anchor
    onclose: () => void
  }

  let { title, placeholder, picks, chosen, anchor, onclose }: Props = $props()

  let open = $state(true)
  let text = $state('')
  /** The row that Enter chooses. */
  let at = $state(0)
  let input = $state<HTMLInputElement>()
  let list = $state<HTMLElement>()
  const found = $derived(picks.filter(({ label, id }) => isMatch(text, false, [label, id])))

  $effect(() => input?.focus())
  $effect(() => {
    list?.querySelector(`[data-at="${at}"]`)?.scrollIntoView?.({ block: 'nearest' })
  })

  function choose(pick: Pick | undefined) {
    if (!pick) return
    // What it is about goes away with the box
    pick.onpick()
    onclose()
  }
  function key(event: KeyboardEvent) {
    if (event.key === 'ArrowDown') at = Math.min(at + 1, found.length - 1)
    else if (event.key === 'ArrowUp') at = Math.max(at - 1, 0)
    else if (event.key === 'Enter') choose(found[at])
    else return
    event.preventDefault()
    event.stopPropagation()
  }
</script>

<Popup bind:open {anchor} {onclose} role="dialog" aria-label={title}>
  <div class="box">
    <div>{title}</div>
    <input
      class="kit-input"
      bind:this={input}
      bind:value={text}
      {placeholder}
      aria-label={placeholder ?? title}
      autocomplete="off"
      spellcheck="false"
      oninput={() => (at = 0)}
      onkeydown={key}
    />
    <div class="list" role="listbox" aria-label={title} bind:this={list}>
      {#each found as pick, index (pick.id)}
        <button
          type="button"
          role="option"
          aria-selected={pick.id === chosen}
          tabindex="-1"
          data-at={index}
          class={{ dim: pick.dim, at: index === at }}
          onclick={() => choose(pick)}
          {@attach tooltip(pick.tip ? { text: pick.tip, wide: true } : undefined)}
        >
          {pick.label}
        </button>
      {/each}
    </div>
  </div>
</Popup>

<style>
  .box {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    width: 22rem;
    padding: 0.5rem;
  }

  .list {
    display: flex;
    flex-direction: column;
    max-height: 22rem;
    overflow: auto;
  }

  button {
    flex: none;
    padding: 0.1rem 0.4rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    overflow-wrap: anywhere;
  }

  .at,
  [aria-selected='true'] {
    background: var(--ImGui_Selection);
  }

  button:hover {
    background: var(--ImGui_Selection_Hover);
  }

  .dim {
    color: var(--kit-muted);
  }
</style>
