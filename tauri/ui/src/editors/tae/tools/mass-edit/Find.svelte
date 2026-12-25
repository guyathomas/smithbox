<!-- What to look for, and what was found. -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Button, Checkbox, Combo, finishEdits, IconButton, Section, Select, t, TextField, tooltip } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type {
    Comparison,
    Condition,
    FindScope,
    FormField,
    FoundState,
    MassEditTarget,
  } from '../../../../bindings/ed-tae/tae_edit'
  import type { TimeActPanels } from '../../../../bindings/ed-tae/ui'
  import { run } from '../../ui/shared.svelte'
  import Found from '../Found.svelte'
  import { comparisonOptions, comparisonTip } from '../texts'
  import { startFind } from './find'
  import type { MassEditForm } from './state.svelte'
  import { countOf, fieldLabel, optionsOf, scopes, targets } from './texts'

  interface Props {
    form: MassEditForm
    found: FoundState | null
    isStale: boolean
    panel: TimeActPanels
    clear: () => Promise<void>
  }

  let { form, found, isStale, panel, clear }: Props = $props()

  const api = useProject()
  const view = useView()

  const selected = resource(() => api.call('tae/view/state', { view: view.view }), {
    outdated: (event) =>
      event.kind === 'view-changed' &&
      event.project === api.id &&
      event.editor === 'tae' &&
      event.view === view.view &&
      event.change !== 'Closed',
  })

  /** Why there is nothing to look in. */
  const unavailable = $derived.by(() => {
    if (form.scope === 'AllSources') return undefined
    if (panel.source === null) return t('TAE_MassEditTool_No_Source')
    if (form.scope === 'CurrentSource') return undefined
    if (form.scope === 'SelectedEvents' && !selected.value?.events.length) return t('TAE_MassEditTool_Scope_No_Events')
    if (form.scope === 'CurrentAnimation' && panel.animation === null) return t('TAE_MassEditTool_Scope_No_Animation')
    return panel.timeAct === null ? t('TAE_MassEditTool_Scope_No_TimeAct') : undefined
  })

  const types = resource(() => {
    // Another source can have other ones
    void panel.source
    return api.call('tae/mass-edit/event-types', { view: view.view })
  })
  const askFields = (eventType: number | null) =>
    api.call('tae/mass-edit/condition-fields', { view: view.view, target: form.target, eventType })
  const fields = resource(() => {
    void panel.source
    return askFields(form.eventType)
  })

  // A text is told from a number and a name by what it begins with
  const asText = (text: string) => `"${text}`
  const textOf = (value: string) => (value.startsWith('"') ? value.slice(1) : undefined)

  async function pickType(value: string) {
    const text = textOf(value)
    form.event = text ?? ''
    form.eventType = text !== undefined || !value ? null : Number(value)
    // The fields that were chosen belong to a type
    if (form.target === 'Events') form.keepFields(await askFields(form.eventType))
  }

  function pickField(condition: Condition, value: string) {
    const text = textOf(value)
    Object.assign(condition, { field: text ?? value, isPicked: text === undefined && !!value })
    // A value that is chosen from a list is only ever the same or not
    if (choicesOf(condition).length && !isSame(condition.comparison)) condition.comparison = 'Equals'
  }
  const isSame = (comparison: Comparison) => comparison === 'Equals' || comparison === 'NotEquals'
  const fieldOf = ({ field, isPicked }: Condition): FormField | undefined =>
    isPicked ? fields.value?.find(({ name }) => name === field) : undefined
  const choicesOf = (condition: Condition) => fieldOf(condition)?.choices ?? []

  function find() {
    // With the mouse the last field may not have been left yet
    finishEdits()
    if (!unavailable) void startFind(api, view.view, form)
  }

  /** How many the filter leaves. */
  let shown = $state<number>()
  const eventTip = $derived(
    t(form.target === 'Events' ? 'TAE_MassEditTool_Event_Header_TT' : 'TAE_MassEditTool_Event_Header_Animations_TT'),
  )
</script>

{#snippet value(condition: Condition, key: 'value' | 'value2', hint: string, tip: string)}
  <TextField
    value={condition[key]}
    oncommit={(typed) => void (condition[key] = typed)}
    label={hint}
    placeholder={hint}
    {@attach tooltip(tip)}
  />
{/snippet}

<Section title={t('TAE_MassEditTool_Scope_Header')} tip={t('TAE_MassEditTool_Scope_Header_TT')}>
  <Select
    value={form.scope}
    options={optionsOf(scopes).filter(({ value }) => form.target === 'Events' || value !== 'SelectedEvents')}
    onselect={(scope) => void (form.scope = scope as FindScope)}
    label={t('TAE_MassEditTool_Scope_Header')}
    tip={t(`${scopes[form.scope]}_TT`)}
  />
  {#if unavailable}<p>{unavailable}</p>{/if}
  {#if form.scope === 'AllSources' && panel.scanned < panel.toScan}
    <p>{t('TAE_SearchTool_Global_Scanning', panel.scanned, panel.toScan)}</p>
  {/if}
</Section>

<Section title={t('TAE_MassEditTool_Target_Header')} tip={t('TAE_MassEditTool_Target_Header_TT')}>
  <Select
    value={form.target}
    options={optionsOf(targets)}
    onselect={(target) => form.setTarget(target as MassEditTarget)}
    label={t('TAE_MassEditTool_Target_Header')}
    tip={t('TAE_MassEditTool_Target_Header_TT')}
  />
</Section>

<Section title={t('TAE_MassEditTool_Animation_Header')} tip={t('TAE_MassEditTool_Animation_Header_TT')}>
  <TextField
    value={form.animation}
    oncommit={(typed) => void (form.animation = typed)}
    label={t('TAE_MassEditTool_Animation_Header')}
    placeholder={t('TAE_MassEditTool_Any_Hint')}
    {@attach tooltip(t('TAE_MassEditTool_Animation_Header_TT'))}
  />
</Section>

<Section title={t('TAE_MassEditTool_Event_Header')} tip={eventTip}>
  <Combo
    value={form.eventType === null ? form.event && asText(form.event) : `${form.eventType}`}
    options={[
      { value: '', label: t('TAE_MassEditTool_Event_Any') },
      ...(types.value ?? []).map(({ eventType, label }) => ({ value: `${eventType}`, label })),
    ]}
    typed={(text) => ({ value: asText(text), label: t('TAE_MassEditTool_Event_Match_Text', text) })}
    text={form.eventType === null
      ? t(form.exact ? 'TAE_MassEditTool_Event_Text_Exact_Preview' : 'TAE_MassEditTool_Event_Text_Preview', form.event)
      : `[${form.eventType}]`}
    note={types.value?.length === 0 ? t('TAE_MassEditTool_No_Template') : undefined}
    onselect={pickType}
    label={t('TAE_MassEditTool_Event_Header')}
    tip={eventTip}
  />
</Section>

<Section title={t('TAE_MassEditTool_Conditions_Header')} tip={t('TAE_MassEditTool_Conditions_Header_TT')}>
  {#each form.conditions as condition, index (condition)}
    {const choices = $derived(choicesOf(condition))}
    <div class="part">
      <div class="line">
        <Combo
          value={condition.field && !condition.isPicked ? asText(condition.field) : condition.field}
          options={[
            { value: '', label: t('TAE_MassEditTool_Field_Any') },
            ...(fields.value ?? []).map((field) => ({ value: field.name, label: fieldLabel(field) })),
          ]}
          typed={(text) => ({ value: asText(text), label: t('TAE_MassEditTool_Field_Match_Text', text) })}
          text={condition.isPicked
            ? condition.field
            : t(
                form.exact ? 'TAE_MassEditTool_Field_Text_Exact_Preview' : 'TAE_MassEditTool_Field_Text_Preview',
                condition.field,
              )}
          note={form.target === 'Events' && form.eventType === null
            ? t('TAE_MassEditTool_Field_Pick_Event_Type')
            : undefined}
          onselect={(field) => pickField(condition, field)}
          label={t('TAE_MassEditTool_Conditions_Header')}
          tip={t('TAE_MassEditTool_Field_TT')}
        />
        <IconButton
          icon="Minus"
          label={t('TAE_MassEditTool_Condition_Remove_TT')}
          onclick={() => form.conditions.splice(index, 1)}
        />
      </div>
      <div class="line">
        <div class="how">
          <Select
            value={condition.comparison}
            options={comparisonOptions().filter(({ value }) => !choices.length || isSame(value as Comparison))}
            onselect={(comparison) => void (condition.comparison = comparison as Comparison)}
            label={t('TAE_SearchTool_Value')}
            tip={comparisonTip(condition.comparison)}
          />
        </div>
        {#if choices.length}
          <Select
            value={condition.value}
            options={[{ value: '', label: t('TAE_MassEditTool_Value_Any') }, ...choices]}
            onselect={(value) => void (condition.value = value)}
            label={t('TAE_MassEditTool_Step_Value_Hint')}
            tip={t('TAE_MassEditTool_Value_TT')}
          />
        {:else if condition.comparison === 'Between'}
          {const tip = $derived(t('TAE_MassEditTool_Value_Between_TT'))}
          {@render value(condition, 'value', t('TAE_MassEditTool_Value_Low_Hint'), tip)}
          {@render value(condition, 'value2', t('TAE_MassEditTool_Value_High_Hint'), tip)}
        {:else}
          {const type = $derived(fieldOf(condition)?.valueType)}
          {const tip = $derived(type ? t('TAE_MassEditTool_Value_Typed_TT', type) : t('TAE_MassEditTool_Value_TT'))}
          {@render value(condition, 'value', t('TAE_MassEditTool_Any_Hint'), tip)}
        {/if}
      </div>
    </div>
  {/each}
  <div>
    <Button tip={t('TAE_MassEditTool_Condition_Add_TT')} onclick={form.addCondition}>
      {t('TAE_MassEditTool_Condition_Add')}
    </Button>
  </div>
</Section>

<Section title={t('TAE_MassEditTool_Options_Header')} tip={t('TAE_MassEditTool_Options_Header_TT')}>
  <Checkbox checked={form.exact} onchange={(on) => void (form.exact = on)} tip={t('TAE_MassEditTool_Exact_TT')}>
    {t('TAE_MassEditTool_Exact')}
  </Checkbox>
</Section>

<div class="buttons">
  <Button primary disabled={unavailable ?? form.work.running} tip={t('TAE_MassEditTool_Find_TT')} onclick={find}>
    {t('TAE_MassEditTool_Find')}
  </Button>
  <Button tip={t('TAE_MassEditTool_Clear_TT')} onclick={() => run(clear())}>{t('TAE_MassEditTool_Clear')}</Button>
</div>

{#if found}
  {const title = $derived(t('TAE_MassEditTool_Matches_Header'))}
  <Section
    {title}
    tip={t('TAE_MassEditTool_Matches_Header_TT')}
    fill={found.count > 0 && form.showMatches}
    bind:open={form.showMatches}
  >
    <p role="status">
      {countOf(found)}
      {#if form.showMatches && shown !== undefined && shown !== found.count}
        {t('TAE_MassEditTool_Matches_Filtered', shown)}
      {/if}
    </p>
    {#if isStale}<p class="warning">{t('TAE_MassEditTool_Matches_Stale')}</p>{/if}
    {#if found.count && form.showMatches}
      <Found finder="MassEdit" label={title} bind:filter={form.matchFilter} bind:count={shown} />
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

  .line {
    display: flex;
    gap: 0.3rem;
    min-width: 0;
  }

  .how {
    display: flex;
    flex: 0 0 35%;
    min-width: 0;
  }

  .buttons {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.3rem;
  }
</style>
