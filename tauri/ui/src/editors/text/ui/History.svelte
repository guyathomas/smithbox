<!-- The steps of this view that can be undone or done again, the latest on top (`TextUndoHistory.cs`). -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { EmptyState, ErrorPanel, t, tooltip } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { StepInfo } from '../../../bindings/sb-edit/save_undo'
  import { run } from './shared.svelte'

  const api = useProject()
  const view = useView()
  const answer = resource(() => api.call('edit/steps', view.history), {
    outdated: (event) =>
      event.kind === 'locale-changed' ||
      (event.kind === 'doc-changed' && event.project === api.id) ||
      (event.kind === 'view-changed' &&
        event.project === api.id &&
        event.editor === 'text' &&
        event.view === view.view &&
        event.change === 'History'),
  })
  const steps = $derived(answer.value)
  const undone = $derived([...(steps?.redo ?? [])].reverse())
</script>

{#snippet step({ name, details }: StepInfo, count: number, isRedo: boolean, onclick: () => void)}
  <button
    class={['step', isRedo && 'undone']}
    disabled={!!steps?.refused}
    aria-current={!isRedo && count === 1 ? 'step' : undefined}
    {onclick}
    {@attach tooltip(t(isRedo ? 'TEXT_History_Redo_TT' : 'TEXT_History_Undo_TT', count))}
  >
    <span>{name}</span>
    {#if details}<span class="details">{details}</span>{/if}
  </button>
{/snippet}

{#if answer.error && !steps}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if steps && !steps.undo.length && !steps.redo.length}
  <EmptyState title={t('TEXT_History_Empty')} />
{:else if steps}
  <div class="history">
    <p>{t('TEXT_History_Hint')}</p>
    <div class="steps">
      {#if undone.length}
        <h3>{t('TEXT_History_Redo_Header', undone.length)}</h3>
        {#each undone as one, at (one.id)}
          {@render step(one, undone.length - at, true, () =>
            run(api.call('edit/redo-to', { ...view.history, step: one.id })),
          )}
        {/each}
      {/if}
      {#if steps.undo.length}
        <h3>{t('TEXT_History_Undo_Header', steps.undo.length)}</h3>
        {#each steps.undo as one, at (one.id)}
          {@render step(one, at + 1, false, () => run(api.call('edit/undo-to', { ...view.history, step: one.id })))}
        {/each}
      {/if}
    </div>
  </div>
{/if}

<style>
  .history {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    height: 100%;
    min-height: 0;
    padding: 0.4rem;
  }

  p,
  h3 {
    margin: 0;
    color: var(--kit-muted);
  }

  h3 {
    padding: 0.3rem 0.4rem;
    font-size: inherit;
  }

  .steps {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }

  .step {
    display: flex;
    gap: 0.6rem;
    width: 100%;
    padding: 0.15rem 0.4rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    white-space: nowrap;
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

  .details {
    color: var(--kit-muted);
  }
</style>
