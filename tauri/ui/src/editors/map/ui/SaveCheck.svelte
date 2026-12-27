<!-- What the check before a save found (`MapSaveCheckWindow.cs`). The user can repair it in the editor while this is open. -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Button, Checkbox, Section, t, Table, tooltip } from '$lib/kit'
  import { FloatingWindow, settingsOf } from '$lib/shell'
  import type { Severity } from '../../../bindings/ed-map/check-search'
  import { isOf, run, sharedOf } from './shared.svelte'
  import { checkAgain, countOf, found, saveAnyway, saveCheck } from './save-check.svelte'

  const api = useProject()
  const settings = settingsOf(['MapEditor_SaveCheck_Stop_On_Warnings'])
  const now = $derived(found.get(api.id))
  const problems = $derived(now?.checked.problems ?? [])
  const errors = $derived(countOf(problems, 'Error'))
  const warnings = $derived(countOf(problems, 'Warning'))
  const stopsSave = $derived(errors > 0 || (warnings > 0 && !!settings.values.MapEditor_SaveCheck_Stop_On_Warnings))
  const shown = $derived(problems.filter(({ severity }) => severity === 'Error' || saveCheck.showWarnings))

  // An object can be selected as long as it is there and a view has its map
  const places = resource(
    async () => {
      const objects = [...new Set(problems.map(({ object }) => object))]
      if (!objects.length) return { views: new Map<string, number>(), objects: new Set<number>() }
      const [maps, infos] = await Promise.all([
        api.call('map/maps', { view: 0 }),
        api.call('map/entities/info', { objects }),
      ])
      const open = maps.flatMap(({ name, view, open }): [string, number][] =>
        open && view !== null ? [[name, view]] : [],
      )
      return { views: new Map(open), objects: new Set(infos.map(({ id }) => id)) }
    },
    {
      outdated: (event) => isOf(event, api.id) || (event.kind === 'doc-changed' && event.project === api.id),
    },
  )
  const viewOf = (map: string, object: number) =>
    places.value?.objects.has(object) ? places.value.views.get(map) : undefined

  let box = $state<ReturnType<typeof FloatingWindow>>()
  $effect(() => {
    if (now) box?.toFront()
  })
  const severities: Record<Severity, string> = {
    Error: 'MAP_SaveCheck_Severity_Error',
    Warning: 'MAP_SaveCheck_Severity_Warning',
  }
  const columns = $derived([
    { id: 'severity', label: t('MAP_SaveCheck_Column_Severity'), share: 0.5 },
    { id: 'map', label: t('MAP_SaveCheck_Column_Map'), share: 0.8 },
    { id: 'object', label: t('MAP_SaveCheck_Column_Object') },
    { id: 'problem', label: t('MAP_SaveCheck_Column_Problem'), share: 3 },
  ])
</script>

{#if now}
  <FloatingWindow
    bind:this={box}
    bind:place={saveCheck.place}
    title={t('MAP_SaveCheck_Window_Title')}
    onclose={() => found.delete(api.id)}
  >
    <div class="page">
      <p>{t('MAP_SaveCheck_Hint')}</p>
      <Section title={t('MAP_SaveCheck_Summary_Header')} tip={t('MAP_SaveCheck_Summary_Header_TT')}>
        {#if problems.length}
          {const maps = $derived(new Set(problems.map(({ map }) => map)).size)}
          <p class={{ error: errors > 0 }} role="status">{t('MAP_SaveCheck_Summary', errors, warnings, maps)}</p>
          {#if !stopsSave}<p>{t('MAP_SaveCheck_Summary_Can_Save')}</p>{/if}
        {:else}
          <p role="status">{t('MAP_SaveCheck_Summary_None', now.maps.length)}</p>
        {/if}
      </Section>
      <Section title={t('MAP_SaveCheck_Actions_Header')} tip={t('MAP_SaveCheck_Actions_Header_TT')}>
        <div class="buttons">
          <Button tip={t('MAP_SaveCheck_Check_Again_TT')} onclick={() => run(checkAgain(api, now))}>
            {t('MAP_SaveCheck_Check_Again')}
          </Button>
          {#if now.save}
            {const text = $derived(stopsSave ? 'MAP_SaveCheck_Save_Anyway' : 'MAP_SaveCheck_Save')}
            <Button
              tip={t(`${text}_TT`)}
              onclick={() => {
                const stopped = now
                box?.close()
                run(saveAnyway(api, stopped))
              }}
            >
              {t(text)}
            </Button>
          {/if}
          <Button tip={t('MAP_SaveCheck_Close_TT')} onclick={() => box?.close()}>{t('MAP_SaveCheck_Close')}</Button>
        </div>
      </Section>
      {#if problems.length}
        <Section title={t('MAP_SaveCheck_List_Header')} tip={t('MAP_SaveCheck_List_Header_TT')} fill>
          <div>
            <Checkbox
              checked={saveCheck.showWarnings}
              tip={t('MAP_SaveCheck_Show_Warnings_TT')}
              onchange={(checked) => (saveCheck.showWarnings = checked)}
            >
              {t('MAP_SaveCheck_Show_Warnings')}
            </Checkbox>
          </div>
          <Table {columns} label={t('MAP_SaveCheck_List_Header')} count={shown.length} rowHeight={1.9}>
            {#snippet cell(at, { id })}
              {const problem = $derived(shown[at])}
              {#if !problem}
                <!-- The list became shorter -->
              {:else if id === 'severity'}
                <span class={['kit-cut', problem.severity]}>{t(severities[problem.severity])}</span>
              {:else if id === 'map'}
                <span class="kit-cut" {@attach tooltip(problem.map)}>{problem.map}</span>
              {:else if id === 'object'}
                {const view = $derived(viewOf(problem.map, problem.object))}
                <button
                  class="link kit-cut"
                  aria-disabled={view === undefined}
                  onclick={() => view !== undefined && run(sharedOf(api.id).select(api, view, problem.object))}
                  {@attach tooltip(t(view === undefined ? 'MAP_SaveCheck_Stale_TT' : 'MAP_SaveCheck_Select_TT'))}
                >
                  {now.names.get(problem.object) ?? '-'}
                </button>
              {:else}
                {const { object, path } = $derived(problem)}
                <div class="problem">
                  {#if path !== null && viewOf(problem.map, object) !== undefined}
                    <Button
                      tip={t('MAP_SaveCheck_Clear_TT', path)}
                      onclick={() => run(api.call('map/field/clear-references', { fields: [{ object, path }] }))}
                    >
                      {t('MAP_SaveCheck_Clear')}
                    </Button>
                  {/if}
                  <span class="kit-cut kit-selectable" {@attach tooltip(problem.message)}>{problem.message}</span>
                </div>
              {/if}
            {/snippet}
          </Table>
        </Section>
      {/if}
    </div>
  </FloatingWindow>
{/if}

<style>
  .page {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.8rem;
    min-height: 0;
  }

  p {
    margin: 0;
  }

  .error,
  .Error {
    color: var(--ImGui_Warning_Text_Color);
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem 1rem;
  }

  .problem {
    display: flex;
    gap: 0.4rem;
    align-items: center;
    min-width: 0;
  }

  .problem > :global(button) {
    flex: none;
  }

  span,
  .link {
    display: block;
  }

  .link {
    max-width: 100%;
    padding: 0;
    border: 0;
    background: none;
    color: var(--kit-accent);
    font: inherit;
    text-align: left;
  }

  .link[aria-disabled='true'] {
    color: var(--kit-muted);
  }

  .link:hover:not([aria-disabled='true']) {
    text-decoration: underline;
  }
</style>
