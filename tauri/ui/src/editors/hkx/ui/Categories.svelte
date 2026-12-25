<!-- What the binders with Havok files are divided into (`HavokCategoryView.cs`). -->
<script lang="ts">
  import { ErrorPanel, t } from '$lib/kit'
  import type { Category } from '../../../bindings/ed-havok/editor_ui'
  import { run, useHavok } from './shared.svelte'

  // The behaviors are in the Behavior Editor
  const categories = [
    'Animation',
    'Character',
    'Map_Collision',
    'Asset_Collision',
    'Navmesh',
    'Cutscene',
    'Part_Collidable',
    'Rumble',
  ] as const satisfies readonly Category[]

  const { api, view, info } = useHavok()
  const chosen = $derived(info.value?.category)
</script>

{#if info.error && !info.value}
  <ErrorPanel error={info.error} onretry={info.refresh} />
{:else}
  <div class="list" role="radiogroup" aria-label={t('HAVOK_CategoryView_Header')}>
    {#each categories as category (category)}
      <label class={{ chosen: category === chosen }}>
        <input
          type="radio"
          name="category"
          value={category}
          checked={category === chosen}
          onchange={() => run(api.call('havok/view/category', { view: view.view, category }))}
        />
        {t(`HAVOK_ENUM_HavokCategoryMode_${category}`)}
      </label>
    {/each}
  </div>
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
    white-space: nowrap;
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
