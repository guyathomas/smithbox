<!-- The edits of the maps in this view, and which maps each one changed (`MapHistoryTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, ErrorPanel, Section, Select, t } from '$lib/kit'
  import { StepList } from '$lib/shell'
  import { isOf, run, useMaps } from './shared.svelte'

  const { api, view } = useMaps()
  const answer = resource(
    async () => {
      const [steps, maps] = await Promise.all([
        api.call('edit/steps', view.history),
        api.call('map/history/maps', { view: view.view }),
      ])
      return { steps, maps: new Map(maps.map(({ step, maps }) => [step, maps])) }
    },
    {
      outdated: (event) =>
        event.kind === 'locale-changed' ||
        (event.kind === 'doc-changed' && event.project === api.id) ||
        isOf(event, api.id, view.view),
    },
  )
  const steps = $derived(answer.value?.steps)
  const mapsOf = (step: number) => answer.value?.maps.get(step) ?? []
  const changed = $derived([...new Set([...(answer.value?.maps.values() ?? [])].flat())].sort())
  let wanted = $state('')
  /** A map can have been unloaded, and its steps with it. */
  const shown = $derived(changed.includes(wanted) ? wanted : '')
  const done = $derived(steps?.undo.length ?? 0)
  const all = $derived(done + (steps?.redo.length ?? 0))
  const inMap = $derived([...(answer.value?.maps.values() ?? [])].filter((maps) => maps.includes(shown)).length)

  const withMaps = $derived.by(() => {
    if (!steps) return undefined
    const describe = (list: typeof steps.undo) =>
      list.map((step) => ({ ...step, details: mapsOf(step.id).join(', ') || t('MAP_History_Tool_No_Map') }))
    return { ...steps, undo: describe(steps.undo), redo: describe(steps.redo) }
  })

  /** What a click on a step does. The steps between it and the current one can be about other maps. */
  function tip(count: number, isUndone: boolean) {
    const text = t(isUndone ? 'MAP_History_Tool_Step_Redo_TT' : 'MAP_History_Tool_Step_Undo_TT', count)
    const range = (isUndone ? steps?.redo : steps?.undo)?.slice(0, count) ?? []
    const others = shown ? range.filter(({ id }) => !mapsOf(id).includes(shown)).length : 0
    return others ? `${text}\n${t('MAP_History_Tool_Step_Other_Maps_TT', others, shown)}` : text
  }
</script>

{#snippet move(command: 'edit/undo' | 'edit/redo', text: string, next: string | undefined)}
  <Button
    onclick={() => run(api.call(command, view.history))}
    disabled={next === undefined}
    tip={next === undefined ? t('MAP_History_Tool_Nothing_TT') : t(`${text}_TT`, next)}
  >
    {t(text)}
  </Button>
{/snippet}

{#if answer.error && !answer.value}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if steps && withMaps}
  <div class="page">
    <p class="muted">{t('MAP_History_Tool_Hint')}</p>
    <Section title={t('MAP_History_Tool_Map_Header')} tip={t('MAP_History_Tool_Map_Header_TT')}>
      <div>
        <Select
          value={shown}
          options={[
            { value: '', label: t('MAP_History_Tool_All_Maps') },
            ...changed.map((map) => ({ value: map, label: map })),
          ]}
          label={t('MAP_History_Tool_Map_Header')}
          tip={t('MAP_History_Tool_Map_Filter_TT')}
          onselect={(value) => (wanted = value)}
        />
      </div>
      {#if shown}<p>{t('MAP_History_Tool_Unload_Count', shown, inMap)}</p>{/if}
    </Section>
    <Section title={t('MAP_History_Tool_Steps_Header', done, all)} tip={t('MAP_History_Tool_Steps_Header_TT')}>
      {#if all}
        <StepList
          steps={withMaps}
          history={view.history}
          boxed
          {tip}
          only={shown ? ({ id }) => mapsOf(id).includes(shown) : undefined}
        />
      {:else}
        <p>{t('MAP_History_Tool_Empty')}</p>
      {/if}
    </Section>
    <Section title={t('MAP_History_Tool_Actions_Header')} tip={t('MAP_History_Tool_Actions_Header_TT')}>
      <div class="buttons">
        {@render move('edit/undo', 'MAP_History_Tool_Undo', steps.undo[0]?.name)}
        {@render move('edit/redo', 'MAP_History_Tool_Redo', steps.redo[0]?.name)}
      </div>
    </Section>
  </div>
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }

  p {
    margin: 0;
  }

  .muted {
    color: var(--kit-muted);
  }

  .buttons {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.3rem;
  }
</style>
