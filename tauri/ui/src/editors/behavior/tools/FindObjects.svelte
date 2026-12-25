<!-- What to look for, and what was found: the first page of Variable Assignment and Mass Edit. -->
<script lang="ts" generics="F extends AssignForm | MassEditForm">
  import { Button, Checkbox, finishEdits, IconButton, Section, Select, t, TextField, tooltip } from '$lib/kit'
  import type {
    BehaviorComparison,
    BehaviorObjectKind,
    BehaviorObjectsFound,
  } from '../../../bindings/ed-havok/behavior_tools'
  import type { ProjectApi } from '$lib/api'
  import Choice from './Choice.svelte'
  import Found from './Found.svelte'
  import type { AssignForm, MassEditForm } from './state.svelte'

  interface Props {
    api: ProjectApi
    view: number
    form: F
    /** Before the names of its texts: `HAVOK_VarAssign`. */
    texts: string
    found: BehaviorObjectsFound | null
    /** Whether the inputs are others than those of what was found. */
    isOther: boolean
    /** Why there is nothing to look in. */
    blocked: string | false
    onclear: () => void
  }

  let { api, view, form, texts, found, isOther, blocked, onclear }: Props = $props()

  const isMassEdit = $derived(form.tool === 'MassEdit')
  const kinds = $derived(
    isMassEdit
      ? (['All', 'Clips', 'Selectors', 'StateMachines', 'States', 'Generators', 'Modifiers'] as const)
      : (['Clips', 'Selectors', 'AnyBindable'] as const),
  )
  const kindKey = $derived(isMassEdit ? 'HAVOK_MassEdit_Category' : 'HAVOK_VarAssign_Target')

  const fields = $derived(
    (
      [
        ['class', 'Type'],
        ['name', 'Name'],
        ['animation', 'Animation'],
        ['machine', 'State_Machine'],
      ] as const
    ).filter(([key]) => key !== 'class' || form.hasClass),
  )
  const comparisons = ['Equals', 'NotEquals', 'Less', 'Greater', 'Contains'] as const

  function find() {
    // With the mouse the field may not have been left yet
    finishEdits()
    const args = { view, tool: form.tool, query: form.query }
    void form.job.run((options) => api.startTask('behavior/edit/find', args, options))
  }
</script>

<Section title={t('HAVOK_Tool_Scope_Header')} tip={t(`${texts}_Scope_Header_TT`)}>
  <Choice
    value={form.inBinder ? 'Binder' : 'File'}
    options={(['File', 'Binder'] as const).map((scope) => ({
      value: scope,
      label: t(`HAVOK_Scope_${scope}`),
      tip: t(`HAVOK_Scope_${scope}_TT`),
    }))}
    label={t('HAVOK_Tool_Scope_Header')}
    onselect={(scope) => void (form.inBinder = scope === 'Binder')}
  />
  {#if blocked}<p class="hint">{blocked}</p>{/if}
</Section>

<Section title={t(`${kindKey}_Header`)} tip={t(`${kindKey}_Header_TT`)}>
  <Select
    value={form.kind}
    options={kinds.map((kind) => ({ value: kind, label: t(`${kindKey}_${kind}`), tip: t(`${kindKey}_${kind}_TT`) }))}
    label={t(`${kindKey}_Header`)}
    tip={t(`${kindKey}_${form.kind}_TT`)}
    onselect={(kind) => void (form.kind = kind as BehaviorObjectKind)}
  />
</Section>

<div class="fields">
  {#each fields as [key, name] (key)}
    {const tip = $derived({ text: t(`${texts}_${name}_TT`), wide: true })}
    <span class="kit-cut" {@attach tooltip(tip)}>{t(`${texts}_${name}`)}</span>
    <TextField
      value={form[key]}
      oncommit={(text) => void (form[key] = text)}
      label={t(`${texts}_${name}`)}
      placeholder={t(`${texts}_${name}_Hint`)}
      {@attach tooltip(tip)}
    />
  {/each}
</div>

<Section title={t(`${texts}_Conditions_Header`)} tip={t(`${texts}_Conditions_Header_TT`)}>
  {#each form.conditions as condition, index (condition)}
    <div class="line">
      <TextField
        value={condition.field}
        oncommit={(text) => void (condition.field = text)}
        label={t('HAVOK_VarAssign_Condition_Field_Hint')}
        placeholder={t('HAVOK_VarAssign_Condition_Field_Hint')}
        {@attach tooltip({ text: t('HAVOK_VarAssign_Condition_Field_TT'), wide: true })}
      />
      <div class="how">
        <Select
          value={condition.comparison}
          options={comparisons.map((comparison) => ({
            value: comparison,
            label: t(`HAVOK_VarAssign_Comparison_${comparison}`),
          }))}
          label={t('HAVOK_VarAssign_Condition_Comparison')}
          onselect={(comparison) => void (condition.comparison = comparison as BehaviorComparison)}
        />
      </div>
      <TextField
        value={condition.value}
        oncommit={(text) => void (condition.value = text)}
        label={t('HAVOK_VarAssign_Condition_Value_Hint')}
        placeholder={t('HAVOK_VarAssign_Condition_Value_Hint')}
        {@attach tooltip({ text: t('HAVOK_VarAssign_Condition_Value_TT'), wide: true })}
      />
      <IconButton
        icon="Minus"
        label={t('HAVOK_VarAssign_Condition_Remove_TT')}
        onclick={() => form.conditions.splice(index, 1)}
      />
    </div>
  {/each}
  <div>
    <Button tip={t('HAVOK_VarAssign_Condition_Add_TT')} onclick={() => form.addCondition()}>
      {t('HAVOK_VarAssign_Condition_Add')}
    </Button>
  </div>
</Section>

<Section title={t(`${texts}_Options_Header`)} tip={t(`${texts}_Options_Header_TT`)}>
  <Checkbox checked={form.exact} onchange={(on) => void (form.exact = on)} tip={t(`${texts}_Exact_TT`)}>
    {t('HAVOK_SearchView_Exact')}
  </Checkbox>
</Section>

<div class="buttons">
  <Button primary disabled={blocked} tip={t(`${texts}_Find_TT`)} onclick={find}>{t(`${texts}_Find`)}</Button>
  <Button tip={t(`${texts}_Clear_TT`)} onclick={onclear}>{t(`${texts}_Clear`)}</Button>
</div>

{#if found}
  {const title = $derived(t(`${texts}_Matches_Header`))}
  <Section
    {title}
    tip={t(`${texts}_Matches_Header_TT`)}
    fill={!!found.count && form.showMatches}
    bind:open={form.showMatches}
  >
    <p role="status">
      {found.query.inBinder
        ? t(`${texts}_Matches_Files`, found.count, found.files, found.searched)
        : t(`${texts}_Matches`, found.count)}
    </p>
    {#if found.failed.length}
      <p class="warning" {@attach tooltip({ text: found.failed.join('\n'), wide: true })}>
        {t('HAVOK_VarAssign_Failed_Files', found.failed.length)}
      </p>
    {/if}
    {#if found.isStale}
      <p class="warning">{t(`${texts}_Matches_Data_Stale`)}</p>
    {:else if isOther}
      <p class="warning">{t(`${texts}_Matches_Stale`)}</p>
    {/if}
    {#if found.count && form.showMatches}
      <Found
        source="behavior/edit/matches"
        of={{ view, tool: form.tool }}
        id={found.id}
        label={title}
        bind:filter={form.matchFilter}
      />
    {/if}
  </Section>
{:else if !form.job.running}
  <p class="hint">{t(`${texts}_Not_Run`)}</p>
{/if}

<style>
  .how {
    display: flex;
    flex: 0 0 22%;
    min-width: 0;
  }
</style>
