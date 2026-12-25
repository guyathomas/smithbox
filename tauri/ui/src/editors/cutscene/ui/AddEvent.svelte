<!-- The types of events that can be added, each made like one in the project's cutscenes (`AddEventMenu` of
     `CutsceneTimelineView.cs`). -->
<script lang="ts">
  import { resource, type ProjectApi } from '$lib/api'
  import { Popup, Rows, t, tooltip, type Anchor } from '$lib/kit'
  import { Job } from '$lib/shell'
  import type { EventTemplateInfo } from '../../../bindings/ed-cutscene/ui'

  interface Props {
    api: ProjectApi
    anchor: HTMLElement | Anchor
    /** Where the new event goes. */
    about: string
    onadd: (kind: number) => void
    onclose: () => void
  }
  let { api, anchor, about, onadd, onclose }: Props = $props()

  const answer = resource(() => api.call('cutscene/templates'), {
    outdated: (event) => event.kind === 'view-changed' && event.project === api.id && event.editor === 'cutscene',
  })
  const reading = new Job<unknown>()
  $effect(() => {
    if (answer.value && !answer.value.isRead && !reading.running && !reading.round)
      void reading.run((options) => api.startTask('cutscene/templates/read', undefined, options))
  })

  let search = $state<HTMLInputElement>()
  let rows = $state<ReturnType<typeof Rows>>()
  let query = $state('')
  let at = $state(0)
  const templates = $derived(answer.value?.isRead ? answer.value.templates : undefined)
  const found = $derived((templates ?? []).filter(({ name }) => name.toLowerCase().includes(query.toLowerCase())))

  $effect(() => search?.focus())

  function add(template: EventTemplateInfo | undefined) {
    if (!template) return
    onadd(template.kind)
    onclose()
  }

  function key(event: KeyboardEvent) {
    const steps = { ArrowDown: 1, ArrowUp: -1, PageDown: 10, PageUp: -10 }[event.key]
    if (steps) {
      at = Math.max(0, Math.min(found.length - 1, at + steps))
      rows?.scrollTo(at)
    } else if (event.key === 'Enter') add(found[at])
    else return
    event.preventDefault()
  }
</script>

{#snippet row(index: number)}
  {const template = $derived(found[index])}
  {#if template}
    <!-- The keys are handled where the focus is -->
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_interactive_supports_focus -->
    <div
      id="cutscene-add-{index}"
      class={['type', { at: index === at }]}
      role="option"
      aria-selected={index === at}
      onpointermove={() => (at = index)}
      onclick={() => add(template)}
      {@attach tooltip(template.help)}
    >
      <span class="kit-cut">{template.name}</span>
    </div>
  {/if}
{/snippet}

<Popup open {anchor} {onclose} role="dialog" aria-label={t('CUTSCENE_Timeline_Add_Event')}>
  <div class="box">
    {#if reading.error ?? answer.error}
      <p role="alert">{(reading.error ?? answer.error)?.message}</p>
    {:else if !templates}
      <p>{t('CUTSCENE_Timeline_Templates_Reading')}</p>
    {:else if !templates.length}
      <p>{t('CUTSCENE_Timeline_Templates_None')}</p>
    {:else}
      <p>{about}</p>
      <input
        type="text"
        class="kit-input"
        autocomplete="off"
        spellcheck="false"
        role="combobox"
        aria-expanded="true"
        aria-controls="cutscene-add"
        aria-activedescendant={found.length ? `cutscene-add-${at}` : undefined}
        aria-label={t('CUTSCENE_List_Filter_Hint')}
        placeholder={t('CUTSCENE_List_Filter_Hint')}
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
            id="cutscene-add"
            count={found.length}
            {row}
            role="listbox"
            aria-label={t('CUTSCENE_Timeline_Add_Event')}
          />
        </div>
      {:else}
        <p>{t('KIT_No_Matches')}</p>
      {/if}
    {/if}
  </div>
</Popup>

<style>
  .box {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    width: 22rem;
    max-width: 90vw;
    padding: 0.3rem;
  }

  .rows {
    display: grid;
    height: 16rem;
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
