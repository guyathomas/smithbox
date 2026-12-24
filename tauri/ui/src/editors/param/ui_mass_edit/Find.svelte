<!-- What rows to look for, and those that were found. -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { afterSelecting, Button, Checkbox, Combo, IconButton, Select, t, TextField, tooltip } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { MassEditComparison, MassEditScope, StructuredState } from '../../../bindings/ed-param/ui_mass_edit'
  import FoundRows from './FoundRows.svelte'
  import ParamPicker from './ParamPicker.svelte'
  import Section from './Section.svelte'
  import { newCondition, type MassEditPage } from './state.svelte'
  import { comparisons, scopes } from './texts'

  interface Props {
    page: MassEditPage
    now: StructuredState
    isStale: boolean
    run: (act: () => Promise<StructuredState | null>) => Promise<void>
  }

  let { page, now, isStale, run }: Props = $props()

  const api = useProject()
  const view = useView()
  const found = $derived(now.found)

  /** Why there is nothing to look in. */
  const unavailable = $derived.by(() => {
    if (page.scope === 'AllParams') return false
    if (page.scope === 'ChosenParams') return !page.params.length && t('PARAM_StructuredMassEdit_Scope_No_Chosen')
    if (now.param === null) return t('PARAM_StructuredMassEdit_Scope_No_Param')
    return page.scope === 'SelectedRows' && !now.selected && t('PARAM_StructuredMassEdit_Scope_No_Rows')
  })

  // They depend on the param that is shown, so they are asked for whenever the list opens
  const fields = async () => {
    const of = { kind: 'Scope' as const, scope: page.scope, params: [...page.params] }
    const answer = await api.call('param/structured/fields', { view: view.view, of })
    page.labels = new Map(answer.fields.map(({ field, label }) => [field, label]))
    return answer.fields.map(({ field, label }) => ({ value: field, label }))
  }

  const find = () =>
    run(() => afterSelecting(() => api.call('param/structured/find', { view: view.view, query: page.query })))
  const clear = () => {
    page.clear()
    return run(() => api.call('param/structured/clear', { view: view.view }))
  }

  const shown = resource(async () => {
    const { search, exact } = page.matchFilter
    // Another search has other rows
    return found && search ? await api.call('param/structured/shown', { view: view.view, search, exact }) : undefined
  })
</script>

<Section title={t('PARAM_StructuredMassEdit_Scope_Header')} tip={t('PARAM_StructuredMassEdit_Scope_Header_TT')}>
  <Select
    value={page.scope}
    options={Object.entries(scopes).map(([value, key]) => ({ value, label: t(key) }))}
    onselect={(scope) => void (page.scope = scope as MassEditScope)}
    label={t('PARAM_StructuredMassEdit_Scope_Header')}
    tip={t(`${scopes[page.scope]}_TT`)}
  />
  {#if page.scope === 'ChosenParams'}<ParamPicker {page} />{/if}
  {#if unavailable}
    <p>{unavailable}</p>
  {:else if page.scope === 'SelectedRows' || page.scope === 'ActiveParam'}
    <p>{t('PARAM_StructuredMassEdit_Scope_Active', now.param)}</p>
  {/if}
</Section>

<Section title={t('PARAM_StructuredMassEdit_IDs')} tip={t('PARAM_StructuredMassEdit_IDs_TT')}>
  <TextField
    value={page.filter.ids}
    oncommit={(text) => void (page.filter.ids = text)}
    label={t('PARAM_StructuredMassEdit_IDs')}
    placeholder={t('PARAM_StructuredMassEdit_IDs_Hint')}
    {@attach tooltip(t('PARAM_StructuredMassEdit_IDs_TT'))}
  />
</Section>

<Section title={t('PARAM_StructuredMassEdit_Name')} tip={t('PARAM_StructuredMassEdit_Name_TT')}>
  <TextField
    value={page.filter.name}
    oncommit={(text) => void (page.filter.name = text)}
    label={t('PARAM_StructuredMassEdit_Name')}
    placeholder={t('PARAM_StructuredMassEdit_Name_Hint')}
    {@attach tooltip(t('PARAM_StructuredMassEdit_Name_TT'))}
  />
</Section>

<Section
  title={t('PARAM_StructuredMassEdit_Conditions_Header')}
  tip={t('PARAM_StructuredMassEdit_Conditions_Header_TT')}
>
  {#each page.conditions as condition, index (condition)}
    {const isBetween = $derived(condition.comparison === 'Between')}
    {const tip = $derived(t(`PARAM_StructuredMassEdit_${isBetween ? 'Value_Between' : 'Condition_Value'}_TT`))}
    {const hint = $derived(t(`PARAM_StructuredMassEdit_${isBetween ? 'Value_Low' : 'Condition_Value'}_Hint`))}
    <div class="part">
      <div class="line">
        <Combo
          value={condition.field}
          options={fields}
          text={page.labels.get(condition.field)}
          target={[page.scope, ...page.params]}
          onselect={(field) => void (condition.field = field)}
          label={t('PARAM_StructuredMassEdit_Pick_Field')}
          placeholder={t('PARAM_StructuredMassEdit_Pick_Field')}
          tip={t('PARAM_StructuredMassEdit_Condition_Field_TT')}
        />
        <IconButton
          icon="Minus"
          label={t('PARAM_StructuredMassEdit_Condition_Remove_TT')}
          onclick={() => page.conditions.splice(index, 1)}
        />
      </div>
      <div class="line">
        <div class="how">
          <Select
            value={condition.comparison}
            options={Object.entries(comparisons).map(([value, key]) => ({ value, label: t(key) }))}
            onselect={(comparison) => void (condition.comparison = comparison as MassEditComparison)}
            label={t('PARAM_StructuredMassEdit_Comparison')}
            tip={t(`${comparisons[condition.comparison]}_TT`)}
          />
        </div>
        <TextField
          value={condition.value}
          oncommit={(text) => void (condition.value = text)}
          label={hint}
          placeholder={hint}
          {@attach tooltip(tip)}
        />
        {#if isBetween}
          <TextField
            value={condition.value2}
            oncommit={(text) => void (condition.value2 = text)}
            label={t('PARAM_StructuredMassEdit_Value_High_Hint')}
            placeholder={t('PARAM_StructuredMassEdit_Value_High_Hint')}
            {@attach tooltip(tip)}
          />
        {/if}
      </div>
    </div>
  {/each}
  <div>
    <Button
      tip={t('PARAM_StructuredMassEdit_Condition_Add_TT')}
      onclick={() => void page.conditions.push(newCondition())}
    >
      {t('PARAM_StructuredMassEdit_Condition_Add')}
    </Button>
  </div>
</Section>

<Section title={t('PARAM_StructuredMassEdit_Options_Header')} tip={t('PARAM_StructuredMassEdit_Options_Header_TT')}>
  <Checkbox
    checked={page.filter.exactName}
    onchange={(on) => void (page.filter.exactName = on)}
    tip={t('PARAM_StructuredMassEdit_Exact_Name_TT')}
  >
    {t('PARAM_StructuredMassEdit_Exact_Name')}
  </Checkbox>
  <Checkbox
    checked={page.filter.modifiedOnly}
    onchange={(on) => void (page.filter.modifiedOnly = on)}
    tip={t('PARAM_StructuredMassEdit_Modified_Only_TT')}
  >
    {t('PARAM_StructuredMassEdit_Modified_Only')}
  </Checkbox>
</Section>

<Section title={t('PARAM_StructuredMassEdit_Actions_Header')} tip={t('PARAM_StructuredMassEdit_Actions_Header_TT')}>
  <div class="line">
    <Button primary disabled={unavailable} tip={t('PARAM_StructuredMassEdit_Find_TT')} onclick={find}>
      {t('PARAM_StructuredMassEdit_Find')}
    </Button>
    <Button tip={t('PARAM_StructuredMassEdit_Clear_TT')} onclick={clear}>
      {t('PARAM_StructuredMassEdit_Clear')}
    </Button>
  </div>
  {#if now.problem !== null}<p class="warning" role="alert">{now.problem}</p>{/if}
</Section>

{#if found}
  <Section
    title={t('PARAM_StructuredMassEdit_Matches_Header')}
    tip={t('PARAM_StructuredMassEdit_Matches_Header_TT')}
    bind:open={page.showMatches}
  >
    <p role="status">
      {t('PARAM_StructuredMassEdit_Matches', found.rows, found.params)}
      {#if shown.value !== undefined && shown.value !== found.rows}
        {t('PARAM_StructuredMassEdit_Matches_Filtered', shown.value)}
      {/if}
    </p>
    {#if isStale}<p class="warning">{t('PARAM_StructuredMassEdit_Matches_Stale')}</p>{/if}
    {#if found.rows && page.showMatches}
      <FoundRows
        source="param/structured/matches"
        label={t('PARAM_StructuredMassEdit_Matches_Header')}
        args={{ found: found.id }}
        bind:filter={page.matchFilter}
      />
    {/if}
  </Section>
{/if}

<style>
  .part + .part {
    padding-top: 0.3rem;
    border-top: 1px solid var(--kit-line);
  }

  .part {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  .line {
    display: flex;
    gap: 0.3rem;
    min-width: 0;
  }

  .how {
    display: flex;
    flex: 0 0 30%;
    min-width: 0;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
