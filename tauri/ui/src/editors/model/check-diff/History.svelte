<!-- The edits of the model in this view, and the models it showed before that keep theirs (`ModelHistoryTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, ErrorPanel, RangeField, Section, t, tooltip } from '$lib/kit'
  import { report, StepList } from '$lib/shell'
  import type { ParkedModel } from '../../../bindings/ed-model/model_edits'
  import { isOf, run, useModels, useSettings } from '../ui/shared.svelte'

  const { api, view, shared } = useModels()
  const settings = useSettings()
  const answer = resource(
    async () => {
      const [steps, state] = await Promise.all([
        api.call('edit/steps', view.history),
        api.call('model/view/state', { view: view.view }),
      ])
      return { steps, state }
    },
    {
      outdated: (event) =>
        event.kind === 'locale-changed' ||
        (event.kind === 'doc-changed' && event.project === api.id) ||
        isOf(event, api.id, view.view),
    },
  )
  const steps = $derived(answer.value?.steps)
  const state_ = $derived(answer.value?.state)
  const model = $derived(state_?.model)
  const kept = $derived(state_?.parked ?? [])
  const done = $derived(model ? (steps?.undo.length ?? 0) : 0)
  const undone = $derived(model ? (steps?.redo.length ?? 0) : 0)
  const limit = $derived(settings.values.ModelEditor_History_Parked_Limit ?? 0)

  /** As the list of files does, which then shows its file. */
  function load({ file, name }: ParkedModel) {
    const args = { view: view.view, file, load: { kind: 'named' as const, name, orFirst: false } }
    void shared
      .choosing(view.view)
      .run((options) => api.startTask('model/view/choose', args, options))
      .then((error) => error && report(error))
  }
</script>

{#snippet move(command: 'edit/undo' | 'edit/redo', text: string, next: string | undefined)}
  <Button
    onclick={() => run(api.call(command, view.history))}
    disabled={next === undefined}
    tip={next === undefined ? t('MODEL_History_Tool_Nothing_TT') : t(`${text}_TT`, next)}
  >
    {t(text)}
  </Button>
{/snippet}

{#if answer.error && !answer.value}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if steps}
  <div class="page">
    <p class="muted">{t('MODEL_History_Tool_Hint')}</p>
    <Section
      title={t('MODEL_History_Tool_Steps_Header', done, done + undone)}
      tip={t('MODEL_History_Tool_Steps_Header_TT')}
    >
      {#if !model}
        <p>{t('MODEL_History_Tool_No_Model')}</p>
      {:else if done + undone}
        <StepList
          {steps}
          history={view.history}
          boxed
          tip={(count, isUndone) =>
            t(isUndone ? 'MODEL_History_Tool_Step_Redo_TT' : 'MODEL_History_Tool_Step_Undo_TT', count)}
        />
      {:else}
        <p>{t('MODEL_History_Tool_Empty', model.name)}</p>
      {/if}
    </Section>
    {#if model}
      <Section title={t('MODEL_History_Tool_Actions_Header')} tip={t('MODEL_History_Tool_Actions_Header_TT')}>
        <div class="buttons">
          {@render move('edit/undo', 'MODEL_History_Tool_Undo', steps.undo[0]?.name)}
          {@render move('edit/redo', 'MODEL_History_Tool_Redo', steps.redo[0]?.name)}
        </div>
      </Section>
    {/if}
    <Section
      title={t('MODEL_History_Tool_Kept_Header', kept.length, limit)}
      tip={t('MODEL_History_Tool_Kept_Header_TT')}
    >
      <div {@attach tooltip(t('MODEL_History_Tool_Kept_Limit_TT'))}>
        <RangeField
          value={limit}
          range={{ min: 0, max: 16, step: 1 }}
          label={t('MODEL_History_Kept_Limit')}
          onchange={(value) => settings.set({ ModelEditor_History_Parked_Limit: value })}
          bare
        />
      </div>
      {#each kept as one (one.model)}
        <div class="kept" role="group" aria-label={one.name}>
          <span class="name kit-cut" {@attach tooltip(t('MODEL_History_Tool_Kept_Row_TT', one.steps))}>
            {one.name}{one.unsaved ? '*' : ''}
            <span class="muted">{t('MODEL_History_Tool_Kept_Steps', one.steps)}</span>
          </span>
          <Button tip={t('MODEL_History_Tool_Kept_Load_TT')} onclick={() => load(one)}>
            {t('MODEL_History_Tool_Kept_Load')}
          </Button>
          <Button
            tip={t(one.unsaved ? 'MODEL_History_Tool_Kept_Forget_Unsaved_TT' : 'MODEL_History_Tool_Kept_Forget_TT')}
            onclick={() => run(api.call('model/forget', { model: one.model }))}
          >
            {t('MODEL_History_Tool_Kept_Forget')}
          </Button>
        </div>
      {:else}
        <p>{t('MODEL_History_Tool_Kept_None')}</p>
      {/each}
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

  .kept {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  .name {
    flex: 1;
  }
</style>
