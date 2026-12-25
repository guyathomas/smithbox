<!-- What to look for, and what was found. -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Button, Checkbox, finishEdits, IconButton, Section, Select, t, TextField, tooltip } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { ModelViewState } from '../../../bindings/ed-model/model_edits'
  import type { ModelFoundKind, ModelMassEditState, ModelScope } from '../../../bindings/ed-model/search_massedit'
  import ConditionInput from './ConditionInput.svelte'
  import { startFind } from './find'
  import Found from './Found.svelte'
  import ListSelect from './ListSelect.svelte'
  import { newCondition, type MassEditForm } from './state.svelte'
  import { kinds, optionsOf, scopes } from './texts'

  interface Props {
    form: MassEditForm
    now: ModelMassEditState
    isStale: boolean
    shown: ModelViewState
    call: (act: () => Promise<unknown>) => Promise<void>
  }

  let { form, now, isStale, shown, call }: Props = $props()

  const api = useProject()
  const view = useView()
  const found = $derived(now.found)

  /** Why there is nothing to look in. Only the task knows whether the root is selected. */
  const unavailable = $derived(
    form.scope !== 'AllModels' && !shown.model ? t('MODEL_MassEditTool_No_Model') : undefined,
  )

  function find() {
    finishEdits()
    void startFind(api, view.view, form)
  }

  function clear() {
    form.clear()
    form.job.cancel()
    form.job.error = undefined
    return call(() => api.call('model/mass-edit/clear', { view: view.view }))
  }

  const filtered = resource(async () => {
    const { search, exact } = form.matchFilter
    // Another search has other rows
    return found && search ? await api.call('model/mass-edit/shown', { view: view.view, search, exact }) : undefined
  })
</script>

<Section title={t('MODEL_MassEditTool_Scope_Header')} tip={t('MODEL_MassEditTool_Scope_Header_TT')}>
  <Select
    value={form.scope}
    options={optionsOf(scopes)}
    onselect={(scope) => void (form.scope = scope as ModelScope)}
    label={t('MODEL_MassEditTool_Scope_Header')}
    tip={t(`${scopes[form.scope]}_TT`)}
  />
  {#if unavailable}<p>{unavailable}</p>{/if}
</Section>
{#if form.scope === 'AllModels'}<ListSelect bind:list={form.list} />{/if}

<div class="names">
  {#if form.hasModel}
    <span class="kit-cut" {@attach tooltip(t('MODEL_MassEditTool_Model_TT'))}>{t('MODEL_MassEditTool_Model')}</span>
    <TextField
      value={form.model}
      oncommit={(typed) => void (form.model = typed)}
      label={t('MODEL_MassEditTool_Model')}
      {@attach tooltip(t('MODEL_MassEditTool_Model_TT'))}
    />
  {/if}
  <span class="kit-cut" {@attach tooltip(t('MODEL_MassEditTool_Object_TT'))}>{t('MODEL_MassEditTool_Object')}</span>
  <div class="line">
    <Select
      value={form.kind ?? ''}
      options={[{ value: '', label: t('MODEL_MassEditTool_Kind_Any') }, ...optionsOf(kinds)]}
      onselect={(kind) => void (form.kind = (kind || null) as ModelFoundKind | null)}
      label={t('MODEL_MassEditTool_Object')}
      tip={t('MODEL_MassEditTool_Object_TT')}
    />
    <TextField
      value={form.object}
      oncommit={(typed) => void (form.object = typed)}
      label={t('MODEL_MassEditTool_Object_Name_Hint')}
      placeholder={t('MODEL_MassEditTool_Object_Name_Hint')}
      {@attach tooltip(t('MODEL_MassEditTool_Object_TT'))}
    />
  </div>
</div>

<Section title={t('MODEL_MassEditTool_Conditions_Header')} tip={t('MODEL_MassEditTool_Conditions_Header_TT')}>
  {#each form.conditions as condition, index (condition)}
    <div class="part">
      <ConditionInput
        {condition}
        fieldTip={t('MODEL_MassEditTool_Condition_Field_TT')}
        fieldPlaceholder={t('MODEL_MassEditTool_Condition_Field_Hint')}
        placeholder={t('MODEL_MassEditTool_Condition_Value_Hint')}
      >
        <IconButton
          icon="Minus"
          label={t('MODEL_MassEditTool_Condition_Remove_TT')}
          onclick={() => form.conditions.splice(index, 1)}
        />
      </ConditionInput>
    </div>
  {/each}
  <div>
    <Button tip={t('MODEL_MassEditTool_Condition_Add_TT')} onclick={() => void form.conditions.push(newCondition())}>
      {t('MODEL_MassEditTool_Condition_Add')}
    </Button>
  </div>
</Section>

<Section title={t('MODEL_MassEditTool_Options_Header')} tip={t('MODEL_MassEditTool_Options_Header_TT')}>
  <Checkbox checked={form.exact} onchange={(on) => void (form.exact = on)} tip={t('MODEL_SearchTool_Exact_TT')}>
    {t('MODEL_SearchTool_Exact')}
  </Checkbox>
</Section>

<div class="buttons">
  <Button primary disabled={unavailable} tip={t('MODEL_MassEditTool_Find_TT')} onclick={find}>
    {t('MODEL_MassEditTool_Find')}
  </Button>
  <Button tip={t('MODEL_SearchTool_Clear_TT')} onclick={clear}>{t('MODEL_SearchTool_Clear')}</Button>
</div>

{#if found}
  <Section
    title={t('MODEL_MassEditTool_Matches_Header')}
    tip={t('MODEL_MassEditTool_Matches_Header_TT')}
    fill={found.matches > 0 && form.showMatches}
    bind:open={form.showMatches}
  >
    <p role="status">
      {t('MODEL_MassEditTool_Matches', found.matches, found.models)}
      {#if filtered.value !== undefined && filtered.value !== found.matches}
        {t('MODEL_SearchTool_Results_Filtered', filtered.value)}
      {/if}
    </p>
    {#if isStale}<p class="warning">{t('MODEL_MassEditTool_Matches_Stale')}</p>{/if}
    {#if found.matches && form.showMatches}
      <Found
        source="model/mass-edit/matches"
        label={t('MODEL_MassEditTool_Matches_Header')}
        args={{ id: found.id }}
        bind:filter={form.matchFilter}
      />
    {/if}
  </Section>
{/if}

<style>
  .names {
    display: grid;
    grid-template-columns: fit-content(40%) minmax(0, 1fr);
    align-items: center;
    gap: 0.3rem 0.5rem;
  }

  .line {
    display: flex;
    gap: 0.3rem;
    min-width: 0;
  }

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
