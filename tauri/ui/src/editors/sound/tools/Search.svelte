<!-- Finds events in every bank without opening them, by sound ID, name or alias (`SoundSearchTool.cs`). -->
<script lang="ts">
  import { ApiError, useProject } from '$lib/api'
  import { Alias, EmptyState, ErrorPanel, SearchField, Section, t, Table, tooltip } from '$lib/kit'
  import { navigate } from '$lib/shell'
  import type { FoundSound } from '../../../bindings/ed-sound/backend'
  import { run, sharedOf } from '../ui/shared.svelte'

  const api = useProject()
  const shared = sharedOf(api.id)
  const query = $derived(shared.query.trim())

  let found = $state.raw<{ query: string; events: FoundSound[] }>()
  let error = $state.raw<ApiError>()
  let running = $state(false)

  $effect(() => {
    const text = query
    error = undefined
    if (!text) {
      found = undefined
      running = false
      return
    }
    running = true
    const task = api.startTask('sound/search', text)
    let isOver = false
    task.done
      .then(
        (events) => !isOver && (found = { query: text, events }),
        (reason) => !isOver && (error = ApiError.from(reason)),
      )
      .finally(() => {
        if (!isOver) running = false
        isOver = true
      })
    return () => {
      if (!isOver) void task.cancel().catch(() => {})
      isOver = true
    }
  })

  const events = $derived(found?.events ?? [])
  const columns = $derived([
    { id: 'event', label: t('SOUND_Column_Event'), share: 2 },
    { id: 'alias', label: t('SOUND_Column_Alias'), share: 1.5 },
    { id: 'bank', label: t('SOUND_Column_Bank'), share: 1 },
  ])
  const open = (event: FoundSound, play = '') => run(navigate(`${event.link}${play}`, api.id))
</script>

{#snippet cell(at: number, column: { id: string })}
  {const event = $derived(events[at])}
  {#if event && column.id === 'event'}
    <button
      class="kit-cut"
      onclick={({ detail }) => detail < 2 && open(event)}
      ondblclick={() => open(event, '/play')}
      {@attach tooltip({ text: t('SOUND_Search_Result_TT', event.bankPath), wide: true })}
    >
      {event.event}
    </button>
  {:else if event && column.id === 'alias'}
    {#if event.alias}<Alias text={event.alias} mode="cut" />{/if}
  {:else if event}
    <span class="kit-cut muted" {@attach tooltip(event.bankPath)}>
      {event.bankName}{event.bankAlias ? ` (${event.bankAlias})` : ''}
    </span>
  {/if}
{/snippet}

<div class="tool">
  <p>{t('SOUND_Search_Hint')}</p>
  <Section title={t('SOUND_Search_Query_Header')} tip={t('SOUND_Search_Query_Header_TT')}>
    <SearchField
      value={shared.query}
      onfilter={(text) => void (shared.query = text)}
      label={t('SOUND_Search_Query_Header')}
      tip={t('SOUND_Search_Query_TT')}
    />
  </Section>
  {#if error}<ErrorPanel {error} compact />{/if}
  {#if !query}
    <EmptyState title={t('SOUND_Search_Empty')} />
  {:else if found}
    <Section title={t('SOUND_Search_Results_Header', events.length)} tip={t('SOUND_Search_Results_Header_TT')} fill>
      {#if events.length}
        <div class="results">
          <Table label={t('SOUND_Search_Header')} {columns} count={events.length} {cell} rowHeight={1.8} />
        </div>
      {:else}
        <p role="status">{t('SOUND_Search_None')}</p>
      {/if}
    </Section>
  {:else if running}
    <p class="muted" role="status">{t('SOUND_Search_Indexing')}</p>
  {/if}
</div>

<style>
  .tool {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.7rem;
    min-width: 0;
    padding: 0.4rem;
  }

  p {
    margin: 0;
  }

  .results {
    display: flex;
    flex: 1 0 16rem;
    flex-direction: column;
    min-height: 0;
  }

  .muted {
    color: var(--kit-muted);
  }

  button {
    width: 100%;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    cursor: pointer;
  }
</style>
