<!-- What the check before a save found (`ModelSaveCheckWindow.cs`). The user can repair it in the editor while this is open. -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Button, Checkbox, Section, t, Table, tooltip } from '$lib/kit'
  import { FloatingWindow, settingsOf } from '$lib/shell'
  import type { ModelProblemSeverity } from '../../../bindings/ed-model/check_diff'
  import { run, sharedOf } from '../ui/shared.svelte'
  import { checkAgain, countOf, found, saveAnyway, saveCheck } from './save-check.svelte'

  const api = useProject()
  const settings = settingsOf(['ModelEditor_SaveCheck_Stop_On_Warnings'])
  const now = $derived(found.get(api.id))
  const problems = $derived(now?.checked.problems ?? [])
  const errors = $derived(countOf(problems, 'Error'))
  const warnings = $derived(countOf(problems, 'Warning'))
  const stopsSave = $derived(errors > 0 || (warnings > 0 && !!settings.values.ModelEditor_SaveCheck_Stop_On_Warnings))
  const shown = $derived(
    problems.filter(
      ({ severity }) => severity === 'Error' || (severity === 'Warning' ? saveCheck.showWarnings : saveCheck.showNotes),
    ),
  )
  // An object can be selected as long as it is there and a view shows its model
  const places = resource(
    async () => {
      const asked = shown
      // The window is mounted even in projects where the Model Editor is disabled.
      if (!asked.length) return null
      const { views, docs } = await api.call(
        'model/check/places',
        asked.map(({ model, object }) => ({ model, object })),
      )
      return { asked, views, docs }
    },
    {
      outdated: (event, value) =>
        ((event.kind === 'view-changed' && event.editor === 'model') ||
          (event.kind === 'doc-changed' && event.docs.some((doc) => value?.docs.includes(doc)))) &&
        event.project === api.id,
    },
  )
  const viewOf = (at: number) => (places.value?.asked === shown ? places.value.views[at] : null) ?? null

  let box = $state<ReturnType<typeof FloatingWindow>>()
  $effect(() => {
    if (now) box?.toFront()
  })
  const severities: Record<ModelProblemSeverity, string> = {
    Error: 'MODEL_SaveCheck_Severity_Error',
    Warning: 'MODEL_SaveCheck_Severity_Warning',
    Info: 'MODEL_SaveCheck_Severity_Info',
  }
  const columns = $derived([
    { id: 'severity', label: t('MODEL_SaveCheck_Column_Severity'), share: 0.5 },
    { id: 'model', label: t('MODEL_SaveCheck_Column_Model'), share: 0.6 },
    { id: 'object', label: t('MODEL_SaveCheck_Column_Object') },
    { id: 'problem', label: t('MODEL_SaveCheck_Column_Problem'), share: 3 },
  ])
</script>

{#if now}
  <FloatingWindow
    bind:this={box}
    bind:place={saveCheck.place}
    title={t('MODEL_SaveCheck_Window_Title')}
    onclose={() => found.delete(api.id)}
  >
    <div class="page">
      <p>{t('MODEL_SaveCheck_Hint')}</p>
      <Section title={t('MODEL_SaveCheck_Summary_Header')} tip={t('MODEL_SaveCheck_Summary_Header_TT')}>
        {#if problems.length}
          {const models = $derived(new Set(problems.map(({ model }) => model)).size)}
          <p class={{ error: errors > 0 }} role="status">
            {t('MODEL_SaveCheck_Summary', errors, warnings, countOf(problems, 'Info'), models)}
          </p>
          {#if !stopsSave}<p>{t('MODEL_SaveCheck_Summary_Can_Save')}</p>{/if}
        {:else}
          <p role="status">{t('MODEL_SaveCheck_Summary_None', now.checked.models.length)}</p>
        {/if}
      </Section>
      <Section title={t('MODEL_SaveCheck_Actions_Header')} tip={t('MODEL_SaveCheck_Actions_Header_TT')}>
        <div class="buttons">
          <Button tip={t('MODEL_SaveCheck_Check_Again_TT')} onclick={() => run(checkAgain(api, now))}>
            {t('MODEL_SaveCheck_Check_Again')}
          </Button>
          {#if now.save}
            {const text = $derived(stopsSave ? 'MODEL_SaveCheck_Save_Anyway' : 'MODEL_SaveCheck_Save')}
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
          <Button tip={t('MODEL_SaveCheck_Close_TT')} onclick={() => box?.close()}>
            {t('MODEL_SaveCheck_Close')}
          </Button>
        </div>
      </Section>
      {#if problems.length}
        <Section title={t('MODEL_SaveCheck_List_Header')} tip={t('MODEL_SaveCheck_List_Header_TT')} fill>
          <div class="shown">
            <Checkbox
              checked={saveCheck.showWarnings}
              tip={t('MODEL_SaveCheck_Show_Warnings_TT')}
              onchange={(checked) => (saveCheck.showWarnings = checked)}
            >
              {t('MODEL_SaveCheck_Show_Warnings')}
            </Checkbox>
            <Checkbox
              checked={saveCheck.showNotes}
              tip={t('MODEL_SaveCheck_Show_Info_TT')}
              onchange={(checked) => (saveCheck.showNotes = checked)}
            >
              {t('MODEL_SaveCheck_Show_Info')}
            </Checkbox>
          </div>
          <Table {columns} label={t('MODEL_SaveCheck_List_Header')} count={shown.length} rowHeight={1.7}>
            {#snippet cell(at, { id })}
              {const problem = $derived(shown[at])}
              {#if !problem}
                <!-- The list became shorter -->
              {:else if id === 'severity'}
                <span class={['kit-cut', problem.severity]}>{t(severities[problem.severity])}</span>
              {:else if id === 'model'}
                <span class="kit-cut" {@attach tooltip(problem.modelName)}>{problem.modelName}</span>
              {:else if id === 'object'}
                {const view = $derived(viewOf(at))}
                <button
                  class="link kit-cut"
                  aria-disabled={view === null}
                  onclick={() =>
                    view !== null && problem.object !== null && run(sharedOf(api.id).select(api, view, problem.object))}
                  {@attach tooltip(t(view === null ? 'MODEL_SaveCheck_Not_Loaded_TT' : 'MODEL_SaveCheck_Select_TT'))}
                >
                  {problem.objectName}
                </button>
              {:else}
                <span class="kit-cut kit-selectable" {@attach tooltip(problem.text)}>{problem.text}</span>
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

  .Info {
    color: var(--kit-muted);
  }

  .buttons,
  .shown {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem 1rem;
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
