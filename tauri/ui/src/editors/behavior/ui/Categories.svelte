<!-- What a behavior is divided into (`HavokBehaviorView.DisplayCategoryWindow`). -->
<script lang="ts">
  import { EmptyState, t, tooltip } from '$lib/kit'
  import { CONTENTS, run, useBehavior } from './shared.svelte'

  const { api, of, info } = useBehavior()
  const shown = $derived(info.value)
  // The table of animations needs selectors to list
  const contents = $derived(CONTENTS.filter(({ id }) => id !== 'Animations' || shown?.hasSelectors))
</script>

{#if shown}
  <div class="list" role="radiogroup" aria-label={t('HAVOK_Window_Behavior_Categories')}>
    {#each contents as { id, label, tip } (id)}
      <label class={{ chosen: id === shown.contents }} {@attach tooltip({ text: t(tip), wide: true })}>
        <input
          type="radio"
          name="contents"
          value={id}
          checked={id === shown.contents}
          onchange={() => run(api.call('behavior/contents', { ...of, contents: id }))}
        />
        <span class="kit-cut">{t(label)}</span>
      </label>
    {/each}
  </div>
{:else if shown === null}
  <EmptyState title={t('HAVOK_BehaviorView_No_Behavior')} />
{/if}

<style>
  .list {
    height: 100%;
    overflow: auto;
    padding: 0.3rem 0;
  }

  label {
    position: relative;
    display: flex;
    align-items: center;
    height: var(--kit-row);
    padding: 0 0.6rem;
  }

  /* The colour of the row shows which one it is */
  input {
    position: absolute;
    opacity: 0;
  }

  label:hover {
    background: var(--ImGui_Selection_Hover);
  }

  label.chosen {
    background: var(--ImGui_Selection);
  }

  label:has(:focus-visible) {
    outline: 1px solid var(--kit-accent);
    outline-offset: -1px;
  }
</style>
