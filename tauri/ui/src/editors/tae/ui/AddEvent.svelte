<!-- What a right click beside the events and the button "Add Event" open: selecting all, pasting, and the types of events that
     can be added. -->
<script lang="ts">
  import type { TimeActEventType } from '../../../bindings/ed-tae/ui'
  import { Button, Popup, Rows, t, type Anchor } from '$lib/kit'
  import { keyText } from '$lib/shell'
  import { counted, type GraphActions } from './graph-menus'

  interface Props {
    anchor: HTMLElement | Anchor
    /** Where a new event begins. */
    frame: number
    types: readonly TimeActEventType[] | undefined
    hasEvents: boolean
    copied: number
    act: GraphActions
    oncreate: (eventType: number, frame: number) => void
    onclose: () => void
  }

  let { anchor, frame, types, hasEvents, copied, act, oncreate, onclose }: Props = $props()

  let search = $state<HTMLInputElement>()
  let rows = $state<ReturnType<typeof Rows>>()
  let query = $state('')
  let at = $state(0)
  const found = $derived((types ?? []).filter(({ name }) => name.toLowerCase().includes(query.toLowerCase())))

  $effect(() => search?.focus())

  /** The frame is gone once this is closed. */
  function choose(work: (frame: number) => void) {
    const where = frame
    onclose()
    work(where)
  }
  const create = (type: TimeActEventType | undefined) => {
    if (type) choose((frame) => oncreate(type.eventType, frame))
  }

  function key(event: KeyboardEvent) {
    const steps = { ArrowDown: 1, ArrowUp: -1, PageDown: 10, PageUp: -10 }[event.key]
    if (steps) {
      at = Math.max(0, Math.min(found.length - 1, at + steps))
      rows?.scrollTo(at)
    } else if (event.key === 'Enter') create(found[at])
    else return
    event.preventDefault()
  }
</script>

{#snippet row(index: number)}
  {const type = $derived(found[index])}
  {#if type}
    <!-- The keys are handled where the focus is -->
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_interactive_supports_focus -->
    <div
      id="tae-add-{index}"
      class={['type', { at: index === at }]}
      role="option"
      aria-selected={index === at}
      onpointermove={() => (at = index)}
      onclick={() => create(type)}
    >
      <span class="kit-cut">{type.name}</span>
    </div>
  {/if}
{/snippet}

<Popup open {anchor} {onclose} role="dialog" aria-label={t('TAE_GraphWindow_Add_Event')}>
  <div class="box">
    {#if hasEvents}
      <Button
        plain
        tip={t('TAE_GraphWindow_Select_All')}
        shortcut={keyText('SelectAll')}
        onclick={() => choose(act.selectAll)}
      >
        {t('TAE_GraphWindow_Select_All')}
      </Button>
    {/if}
    {#if copied}
      <Button
        plain
        tip={counted('TAE_GraphWindow_Paste_Event', copied)}
        shortcut={keyText('Paste')}
        onclick={() => choose(act.paste)}
      >
        {counted('TAE_GraphWindow_Paste_Event', copied)}
      </Button>
    {/if}
    {#if types && !types.length}
      <p>{t('TAE_GraphWindow_No_Templates')}</p>
    {:else}
      <input
        type="text"
        class="kit-input"
        autocomplete="off"
        spellcheck="false"
        role="combobox"
        aria-expanded="true"
        aria-controls="tae-add"
        aria-activedescendant={found.length ? `tae-add-${at}` : undefined}
        aria-label={t('TAE_GraphWindow_Add_Event_Filter')}
        placeholder={t('TAE_GraphWindow_Add_Event_Filter')}
        bind:this={search}
        bind:value={
          () => query,
          (text) => {
            query = text
            at = 0
            rows?.scrollToTop()
          }
        }
        onkeydown={key}
      />
      {#if found.length}
        <div class="rows">
          <Rows
            bind:this={rows}
            id="tae-add"
            count={found.length}
            {row}
            role="listbox"
            aria-label={t('TAE_GraphWindow_Add_Event')}
          />
        </div>
      {:else}
        <p>{t(types ? 'KIT_No_Matches' : 'KIT_Loading')}</p>
      {/if}
    {/if}
  </div>
</Popup>

<style>
  .box {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    width: 26rem;
    max-width: 90vw;
    padding: 0.3rem;
  }

  .box :global(button) {
    justify-content: start;
  }

  .rows {
    display: grid;
    height: 20rem;
  }

  .type {
    display: flex;
    align-items: center;
    height: 100%;
    padding: 0 0.5rem;
  }

  .at {
    background: var(--ImGui_Selection);
  }

  p {
    margin: 0.3rem;
    color: var(--kit-muted);
  }
</style>
