<!-- What to look for, and what was found. -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Button, finishEdits, IconButton, Section, Select, t } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { MapMassEditState, MapQueryScope } from '../../../bindings/ed-maptools/query'
  import ConditionInput from './ConditionInput.svelte'
  import { startFind } from './find'
  import Found from './Found.svelte'
  import ObjectInputs from './ObjectInputs.svelte'
  import type { MassEditForm } from './state.svelte'
  import { optionsOf, scopes } from './texts'

  interface Props {
    form: MassEditForm
    now: MapMassEditState
    isStale: boolean
    /** Why there is nothing to look in. */
    unavailable: string | undefined
    call: (act: () => Promise<unknown>) => Promise<void>
  }

  let { form, now, isStale, unavailable, call }: Props = $props()

  const api = useProject()
  const view = useView()
  const found = $derived(now.found)

  function find() {
    finishEdits()
    void startFind(api, view.view, form)
  }

  function clear() {
    form.clear()
    form.job.cancel()
    form.job.error = undefined
    return call(() => api.call('map/mass-edit/clear', { view: view.view }))
  }

  const filtered = resource(async () => {
    const { search, exact } = form.matchFilter
    // Another search has other rows
    return found && search ? await api.call('map/mass-edit/shown', { view: view.view, search, exact }) : undefined
  })
</script>

<Section title={t('MAP_MassEditTool_Scope_Header')} tip={t('MAP_MassEditTool_Scope_Header_TT')}>
  <Select
    value={form.scope}
    options={optionsOf(scopes)}
    onselect={(scope) => void (form.scope = scope as MapQueryScope)}
    label={t('MAP_MassEditTool_Scope_Header')}
    tip={t(`${scopes[form.scope]}_TT`)}
  />
  {#if unavailable}<p>{unavailable}</p>{/if}
</Section>
<ObjectInputs {form} />

<Section title={t('MAP_MassEditTool_Conditions_Header')} tip={t('MAP_MassEditTool_Conditions_Header_TT')}>
  {#each form.conditions as condition, index (condition)}
    <div class="part">
      <ConditionInput
        {condition}
        fieldPlaceholder={t('MAP_MassEditTool_Condition_Field_Hint')}
        placeholder={t('MAP_MassEditTool_Condition_Value_Hint')}
      >
        <IconButton
          icon="Minus"
          label={t('MAP_MassEditTool_Condition_Remove_TT')}
          onclick={() => form.conditions.splice(index, 1)}
        />
      </ConditionInput>
    </div>
  {/each}
  <div>
    <Button tip={t('MAP_MassEditTool_Condition_Add_TT')} onclick={() => form.addCondition()}>
      {t('MAP_MassEditTool_Condition_Add')}
    </Button>
  </div>
</Section>

<div class="buttons">
  <Button primary disabled={unavailable} tip={t('MAP_MassEditTool_Find_TT')} onclick={find}>
    {t('MAP_MassEditTool_Find')}
  </Button>
  <Button tip={t('MAP_MassEditTool_Clear_TT')} onclick={clear}>{t('MAP_MassEditTool_Clear')}</Button>
</div>

{#if found}
  <Section
    title={t('MAP_MassEditTool_Matches_Header')}
    tip={t('MAP_MassEditTool_Matches_Header_TT')}
    fill={found.matches > 0 && form.showMatches}
    bind:open={form.showMatches}
  >
    <p role="status">
      {t('MAP_MassEditTool_Matches', found.matches)}
      {#if found.scope !== 'SelectedMap'}{t('MAP_MassEditTool_Matches_Maps', found.maps)}{/if}
      {#if filtered.value !== undefined && filtered.value !== found.matches}
        {t('MAP_SearchTool_Results_Filtered', filtered.value)}
      {/if}
    </p>
    {#if found.failed.length}<p class="warning">{t('MAPQRY_Failed', found.failed.join(', '))}</p>{/if}
    {#if isStale}<p class="warning">{t('MAP_MassEditTool_Matches_Stale')}</p>{/if}
    {#if found.matches && form.showMatches}
      <Found
        source="map/mass-edit/matches"
        label={t('MAP_MassEditTool_Matches_Header')}
        args={{ id: found.id }}
        bind:filter={form.matchFilter}
      />
    {/if}
  </Section>
{/if}

<style>
  .part {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  .part + .part {
    padding-top: 0.3rem;
    border-top: 1px solid var(--kit-line);
  }

  .buttons {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.3rem;
  }
</style>
