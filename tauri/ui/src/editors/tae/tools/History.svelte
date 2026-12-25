<!-- The edits of this view, oldest first, with those that were undone after them (`TimeActHistoryTool.cs`). -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Button, ErrorPanel, Section, t } from '$lib/kit'
  import { StepList, useView } from '$lib/shell'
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
  const done = $derived(steps?.undo.length ?? 0)
  const undone = $derived(steps?.redo.length ?? 0)
</script>

{#if answer.error && !steps}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if steps}
  <div class="history">
    <p class="hint">{t('TAE_HistoryTool_Hint')}</p>
    <Section title={t('TAE_HistoryTool_Steps_Header', done, done + undone)} tip={t('TAE_HistoryTool_Steps_Header_TT')}>
      {#if !done && !undone}<p>{t('TAE_HistoryTool_Empty')}</p>{/if}
      <StepList
        {steps}
        history={view.history}
        tip={(_, isUndone) => t(isUndone ? 'TAE_HistoryTool_Step_Redo_TT' : 'TAE_HistoryTool_Step_Undo_TT')}
      />
    </Section>
    <div class="buttons">
      <Button
        onclick={() => run(api.call('edit/undo', view.history))}
        disabled={!done}
        tip={t('TAE_HistoryTool_Undo_TT')}
      >
        {t('TAE_HistoryTool_Undo')}
      </Button>
      <Button
        onclick={() => run(api.call('edit/redo', view.history))}
        disabled={!undone}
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

  .hint {
    color: var(--kit-muted);
  }

  .buttons {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.3rem;
  }
</style>
