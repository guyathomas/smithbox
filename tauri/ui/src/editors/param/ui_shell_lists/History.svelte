<!-- The edits of the Param Editor, oldest first (`ParamEditHistoryTool.cs`). Every view writes into this one history. -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Button, EmptyState, ErrorPanel, t, tooltip } from '$lib/kit'
  import { report } from '$lib/shell'
  import { history } from './shared'

  const api = useProject()

  const answer = resource(() => api.call('edit/steps', history), {
    outdated: (event) =>
      event.kind === 'locale-changed' ||
      (event.kind === 'doc-changed' && event.project === api.id) ||
      (event.kind === 'view-changed' &&
        event.project === api.id &&
        event.editor === history.editor &&
        event.change === 'History'),
  })
  const steps = $derived(answer.value)
  const done = $derived([...(steps?.undo ?? [])].reverse())
  const undone = $derived(steps?.redo ?? [])
  const refused = $derived(steps?.refused ?? false)

  const undo = () => void api.call('edit/undo', history).catch(report)
  const redo = () => void api.call('edit/redo', history).catch(report)
  const undoTo = (step: number) => void api.call('edit/undo-to', { ...history, step }).catch(report)
  const redoTo = (step: number) => void api.call('edit/redo-to', { ...history, step }).catch(report)

  let box = $state<HTMLDivElement>()
  // The current step stays in sight
  $effect(() => {
    void done.length
    box?.querySelector('[aria-current]')?.scrollIntoView({ block: 'nearest' })
  })
</script>

{#snippet text(step: { name: string; details: string | null })}
  <span class="name">{step.name}</span>
  {#if step.details}<span class="details">{step.details}</span>{/if}
{/snippet}

{#if answer.error && !steps}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if steps}
  <div class="history">
    <p class="hint">{t('PARAM_EditHistory_Hint')}</p>
    <div class="buttons">
      <Button
        icon="Undo"
        onclick={undo}
        disabled={refused || !done.length}
        tip={done.length ? t('PARAM_EditHistory_Undo_TT', done.at(-1)?.name) : t('PARAM_EditHistory_Nothing_TT')}
      >
        {t('PARAM_EditHistory_Undo')}
      </Button>
      <Button
        icon="Repeat"
        onclick={redo}
        disabled={refused || !undone.length}
        tip={undone.length ? t('PARAM_EditHistory_Redo_TT', undone[0]?.name) : t('PARAM_EditHistory_Nothing_TT')}
      >
        {t('PARAM_EditHistory_Redo')}
      </Button>
    </div>
    {#if !done.length && !undone.length}
      <EmptyState title={t('PARAM_EditHistory_Empty')} />
    {:else}
      <h3 {@attach tooltip(t('PARAM_EditHistory_Steps_Header_TT'))}>
        {t('PARAM_EditHistory_Steps_Header', done.length, done.length + undone.length)}
      </h3>
      <div class="steps" bind:this={box}>
        {#each done as step, index (step.id)}
          <button
            class="step"
            disabled={!!refused}
            aria-current={index === done.length - 1 ? 'step' : undefined}
            onclick={() => undoTo(step.id)}
            {@attach tooltip(t('PARAM_EditHistory_Step_Undo_TT', done.length - index))}
          >
            {@render text(step)}
          </button>
        {/each}
        {#each undone as step, index (step.id)}
          <button
            class="step undone"
            disabled={!!refused}
            onclick={() => redoTo(step.id)}
            {@attach tooltip(t('PARAM_EditHistory_Step_Redo_TT', index + 1))}
          >
            {@render text(step)}
          </button>
        {/each}
      </div>
    {/if}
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

  .hint,
  h3 {
    margin: 0;
  }

  .hint,
  .details {
    color: var(--kit-muted);
  }

  h3 {
    font-size: inherit;
  }

  .buttons {
    display: flex;
    gap: 0.3rem;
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
</style>
