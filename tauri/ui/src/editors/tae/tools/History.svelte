<!-- The edits of this view, oldest first, with those that were undone after them (`TimeActHistoryTool.cs`). -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Button, ErrorPanel, Section, t, tooltip } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { StepInfo } from '../../../bindings/sb-edit/save_undo'
  import { run } from '../ui/shared.svelte'

  const api = useProject()
  const view = useView()
  const answer = resource(() => api.call('edit/steps', view.history), {
    outdated: (event) =>
      event.kind === 'locale-changed' ||
      (event.kind === 'doc-changed' && event.project === api.id) ||
      (event.kind === 'view-changed' &&
        event.project === api.id &&
        event.editor === 'tae' &&
        event.view === view.view &&
        event.change === 'History'),
  })
  const steps = $derived(answer.value)
  const done = $derived([...(steps?.undo ?? [])].reverse())
  const undone = $derived(steps?.redo ?? [])
</script>

{#snippet step({ id, name, details }: StepInfo, isUndone: boolean, isLatest: boolean)}
  <button
    class={['step', isUndone && 'undone']}
    disabled={!!steps?.refused}
    aria-current={isLatest ? 'step' : undefined}
    onclick={() => run(api.call(isUndone ? 'edit/redo-to' : 'edit/undo-to', { ...view.history, step: id }))}
    {@attach tooltip(t(isUndone ? 'TAE_HistoryTool_Step_Redo_TT' : 'TAE_HistoryTool_Step_Undo_TT'))}
  >
    <span>{name}</span>
    {#if details}<span class="details">{details}</span>{/if}
  </button>
{/snippet}

{#if answer.error && !steps}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if steps}
  <div class="history">
    <p class="hint">{t('TAE_HistoryTool_Hint')}</p>
    <Section
      title={t('TAE_HistoryTool_Steps_Header', done.length, done.length + undone.length)}
      tip={t('TAE_HistoryTool_Steps_Header_TT')}
    >
      {#if !done.length && !undone.length}<p>{t('TAE_HistoryTool_Empty')}</p>{/if}
      <div>
        {#each done as one, at (one.id)}{@render step(one, false, at === done.length - 1)}{/each}
        {#each undone as one (one.id)}{@render step(one, true, false)}{/each}
      </div>
    </Section>
    <div class="buttons">
      <Button
        onclick={() => run(api.call('edit/undo', view.history))}
        disabled={!done.length}
        tip={t('TAE_HistoryTool_Undo_TT')}
      >
        {t('TAE_HistoryTool_Undo')}
      </Button>
      <Button
        onclick={() => run(api.call('edit/redo', view.history))}
        disabled={!undone.length}
        tip={t('TAE_HistoryTool_Redo_TT')}
      >
        {t('TAE_HistoryTool_Redo')}
      </Button>
    </div>
  </div>
{/if}

<style>
  .history {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }

  p {
    margin: 0;
  }

  .hint,
  .details {
    color: var(--kit-muted);
  }

  .step {
    display: flex;
    flex-wrap: wrap;
    column-gap: 0.6rem;
    width: 100%;
    padding: 0.15rem 0.4rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
  }

  .step:hover:enabled {
    background: var(--ImGui_Selection_Hover);
  }

  .step[aria-current] {
    background: var(--ImGui_Selection);
  }

  .undone {
    opacity: 0.5;
  }

  .buttons {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.3rem;
  }
</style>
