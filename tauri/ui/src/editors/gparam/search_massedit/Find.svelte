<!-- What to look for, and what was found. -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Button, Checkbox, finishEdits, IconButton, Select, t, TextField, tooltip } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type {
    GparamMassEditState,
    GparamMassEditTarget,
    GparamScope,
  } from '../../../bindings/ed-gparam/search_massedit'
  import type { GparamPanel } from '../../../bindings/ed-gparam/ui'
  import ConditionInput from './ConditionInput.svelte'
  import Found from './Found.svelte'
  import { startFind } from './find'
  import Section from './Section.svelte'
  import { newCondition, scopesOf, type MassEditForm } from './state.svelte'
  import { countOf, optionsOf, scopes, targets } from './texts'

  interface Props {
    form: MassEditForm
    now: GparamMassEditState
    isStale: boolean
    panel: GparamPanel
    call: (act: () => Promise<unknown>) => Promise<void>
  }

  let { form, now, isStale, panel, call }: Props = $props()

  const api = useProject()
  const view = useView()
  const found = $derived(now.found)

  /** Why there is nothing to look in. */
  const unavailable = $derived.by(() => {
    if (form.scope === 'AllFiles') return undefined
    if (!panel.file) return t('GPARAM_MassEditTool_No_File')
    if (form.scope === 'SelectedFile') return undefined
    if (!panel.group) return t('GPARAM_MassEditTool_Scope_No_Group')
    if (form.scope === 'SelectedGroup') return undefined
    if (!panel.field) return t('GPARAM_MassEditTool_Scope_No_Field')
    return form.scope === 'SelectedValues' && !panel.rows.length ? t('GPARAM_MassEditTool_Scope_No_Values') : undefined
  })

  function find() {
    finishEdits()
    void startFind(api, view.view, form)
  }

  function clear() {
    form.clear()
    form.job.cancel()
    form.job.error = undefined
    return call(() => api.call('gparam/mass-edit/clear', { view: view.view }))
  }

  const shown = resource(async () => {
    const { search, exact } = form.matchFilter
    // Another search has other rows
    return found && search ? await api.call('gparam/mass-edit/shown', { view: view.view, search, exact }) : undefined
  })
</script>

{#snippet name(key: 'file' | 'group' | 'field', text: string)}
  {#if form.has[key]}
    <span class="kit-cut" {@attach tooltip(t(`${text}_TT`))}>{t(text)}</span>
    <TextField
      value={form[key]}
      oncommit={(typed) => void (form[key] = typed)}
      label={t(text)}
      {@attach tooltip(t(`${text}_TT`))}
    />
  {/if}
{/snippet}

<Section title={t('GPARAM_MassEditTool_Target_Header')} tip={t('GPARAM_MassEditTool_Target_Header_TT')}>
  <Select
    value={form.target}
    options={optionsOf(targets)}
    onselect={(target) => form.setTarget(target as GparamMassEditTarget)}
    label={t('GPARAM_MassEditTool_Target_Header')}
    tip={t('GPARAM_MassEditTool_Target_Header_TT')}
  />
</Section>

<Section title={t('GPARAM_MassEditTool_Scope_Header')} tip={t('GPARAM_MassEditTool_Scope_Header_TT')}>
  <Select
    value={form.scope}
    options={scopesOf(form.target).map((value) => ({ value, label: t(scopes[value]) }))}
    onselect={(scope) => void (form.scope = scope as GparamScope)}
    label={t('GPARAM_MassEditTool_Scope_Header')}
    tip={t(`${scopes[form.scope]}_TT`)}
  />
  {#if unavailable}<p>{unavailable}</p>{/if}
</Section>

{#if form.has.group || form.has.field}
  <div class="names">
    {@render name('file', 'GPARAM_MassEditTool_File')}
    {@render name('group', 'GPARAM_MassEditTool_Group')}
    {@render name('field', 'GPARAM_MassEditTool_Field')}
  </div>
{/if}

{#if form.has.conditions}
  <Section title={t('GPARAM_MassEditTool_Conditions_Header')} tip={t('GPARAM_MassEditTool_Conditions_Header_TT')}>
    {#each form.conditions as condition, index (condition)}
      <div class="part">
        <ConditionInput {condition} placeholder={t('GPARAM_MassEditTool_Condition_Value_Hint')}>
          <IconButton
            icon="Minus"
            label={t('GPARAM_MassEditTool_Condition_Remove_TT')}
            onclick={() => form.conditions.splice(index, 1)}
          />
        </ConditionInput>
      </div>
    {/each}
    <div>
      <Button tip={t('GPARAM_MassEditTool_Condition_Add_TT')} onclick={() => void form.conditions.push(newCondition())}>
        {t('GPARAM_MassEditTool_Condition_Add')}
      </Button>
    </div>
  </Section>
{/if}

<Section title={t('GPARAM_MassEditTool_Options_Header')} tip={t('GPARAM_MassEditTool_Options_Header_TT')}>
  <Checkbox checked={form.exact} onchange={(on) => void (form.exact = on)} tip={t('GPARAM_SearchTool_Exact_TT')}>
    {t('GPARAM_SearchTool_Exact')}
  </Checkbox>
</Section>

<div class="buttons">
  <Button primary disabled={unavailable} tip={t('GPARAM_MassEditTool_Find_TT')} onclick={find}>
    {t('GPARAM_MassEditTool_Find')}
  </Button>
  <Button tip={t('GPARAM_MassEditTool_Clear_TT')} onclick={clear}>{t('GPARAM_MassEditTool_Clear')}</Button>
</div>

{#if found}
  <Section
    title={t('GPARAM_MassEditTool_Matches_Header')}
    tip={t('GPARAM_MassEditTool_Matches_Header_TT')}
    fill={found.matches > 0 && form.showMatches}
    bind:open={form.showMatches}
  >
    <p role="status">
      {countOf(found)}
      {#if shown.value !== undefined && shown.value !== found.matches}
        {t('GPARAM_SearchTool_Results_Filtered', shown.value)}
      {/if}
    </p>
    {#if isStale}<p class="warning">{t('GPARAM_MassEditTool_Matches_Stale')}</p>{/if}
    {#if found.matches && form.showMatches}
      <Found
        source="gparam/mass-edit/matches"
        label={t('GPARAM_MassEditTool_Matches_Header')}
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
