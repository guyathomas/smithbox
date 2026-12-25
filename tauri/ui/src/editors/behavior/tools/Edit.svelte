<!-- What to do with the fields of what was found, with every change before it is made. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource, type ListRow } from '$lib/api'
  import { Button, Combo, finishEdits, IconButton, Section, Select, t, TextField, tooltip, Tree } from '$lib/kit'
  import type {
    BehaviorEditField,
    BehaviorEditStep,
    BehaviorObjectsFound,
    BehaviorStepOperator,
  } from '../../../bindings/ed-havok/behavior_tools'
  import type { Behavior } from '../ui/shared.svelte'
  import Found from './Found.svelte'
  import { usePlan } from './planning.svelte'
  import type { MassEditForm } from './state.svelte'
  import { operatorOptions, operatorTip } from './texts'

  interface Props {
    behavior: Behavior
    form: MassEditForm
    found: BehaviorObjectsFound | null
    isOther: boolean
    call: (act: () => Promise<unknown>) => Promise<void>
  }

  let { behavior, form, found, isOther, call }: Props = $props()
  const { api, of } = untrack(() => behavior)

  const list = resource(() => {
    void found?.id
    return api.call('behavior/mass-edit/fields', of)
  })
  const fields = $derived(new Map(list.value?.map((field) => [field.name, field])))
  const fieldOptions = $derived(
    [...fields.values()].map(({ name, ty, count, operators }) => ({
      value: name,
      label: count === found?.count ? `m_${name}` : `m_${name}  ${t('HAVOK_MassEdit_Step_Field_Count', count)}`,
      tip: t('HAVOK_MassEdit_Step_Field_Type_TT', ty),
      disabled: !operators.length,
    })),
  )
  function pick(step: BehaviorEditStep, name: string) {
    const field = fields.get(name)
    if (field?.operators.length) form.pick(step, field, fields.get(step.field))
  }

  const applied = $derived(form.applied?.found === found?.id ? form.applied : null)
  const wanted = $derived(form.wanted)
  const planned = usePlan(
    untrack(() => form),
    () => (found?.count && !found.isStale ? found.id : null),
    () => (form.wanted.length ? form.wanted : null),
    (found, steps) => api.call('behavior/mass-edit/plan', { ...of, found, steps }),
    (act) => call(act),
  )
  const plan = $derived(planned.plan)

  function apply() {
    // With the mouse the last field may not have been left yet, and then the plan is another
    finishEdits()
    if (!plan || !found || !planned.isReady || isOther) return
    const id = found.id
    void call(async () => {
      form.applied = { found: id, ...(await api.call('behavior/mass-edit/apply', { ...of, plan: plan.id })) }
    })
  }

  const toggle = ({ id }: ListRow, open: boolean) =>
    void (form.openSkips = open ? [...form.openSkips, id] : form.openSkips.filter((other) => other !== id))
</script>

{#snippet text(step: BehaviorEditStep, key: 'value' | 'value2', hint: string, tip: string)}
  <TextField
    value={step[key]}
    oncommit={(typed) => void (step[key] = typed)}
    label={t(hint)}
    placeholder={t(hint)}
    {@attach tooltip({ text: t(tip), wide: true })}
  />
{/snippet}

{#snippet value(step: BehaviorEditStep, field: BehaviorEditField | undefined)}
  {const { operator } = $derived(step)}
  {#if operator === 'Replace'}
    {@render text(step, 'value', 'MAP_MassEditTool_Step_Find_Hint', 'MAP_MassEditTool_Step_Replace_TT')}
    {@render text(step, 'value2', 'MAP_MassEditTool_Step_Replace_Hint', 'MAP_MassEditTool_Step_Replace_TT')}
  {:else if operator === 'SetRandom' || operator === 'AddRandom'}
    {@render text(step, 'value', 'MAP_SearchTool_Value_Low_Hint', 'MAP_MassEditTool_Step_Random_TT')}
    {@render text(step, 'value2', 'MAP_SearchTool_Value_High_Hint', 'MAP_MassEditTool_Step_Random_TT')}
  {:else if operator === 'Set' && (field?.kind === 'Enum' || field?.kind === 'Bool')}
    {const names = $derived(field.kind === 'Bool' ? ['True', 'False'] : field.options)}
    <Combo
      value={step.value}
      options={names.map((name) => ({ value: name, label: name }))}
      text={step.value}
      label={t('MAP_MassEditTool_Step_Pick_Value')}
      placeholder={t('MAP_MassEditTool_Step_Pick_Value')}
      tip={t('MAP_MassEditTool_Step_Value_TT')}
      onselect={(name) => void (step.value = name)}
    />
  {:else if operator !== 'Toggle'}
    {@render text(
      step,
      'value',
      operator === 'MultiplyBy' || operator === 'DivideBy'
        ? 'MAP_MassEditTool_Step_Factor_Hint'
        : 'MAP_MassEditTool_Step_Value_Hint',
      field?.kind === 'Vector' ? 'MAP_MassEditTool_Step_Vector_TT' : 'MAP_MassEditTool_Step_Value_TT',
    )}
  {/if}
{/snippet}

{#snippet skip({ cells }: ListRow)}
  <span class="kit-cut" {@attach tooltip({ text: cells[0] ?? '', wide: true })}>{cells[0]}</span>
{/snippet}

{#if !found}
  <p>{t('HAVOK_MassEdit_Edit_No_Matches')}</p>
{:else}
  <p>
    {found.query.inBinder
      ? t('HAVOK_MassEdit_Matches_Files', found.count, found.files, found.searched)
      : t('HAVOK_MassEdit_Matches', found.count)}
  </p>
  {#if found.count}
    <Section title={t('HAVOK_MassEdit_Steps_Header')} tip={t('HAVOK_MassEdit_Steps_Header_TT')}>
      {#each form.steps as step, index (step)}
        {const field = $derived(fields.get(step.field))}
        <div class="part">
          <div class="line">
            <Combo
              value={step.field}
              options={fieldOptions}
              text={step.field && `m_${step.field}`}
              label={t('HAVOK_MassEdit_Step_Pick_Field')}
              placeholder={t('HAVOK_MassEdit_Step_Pick_Field')}
              tip={t('HAVOK_MassEdit_Step_Field_TT')}
              onselect={(name) => pick(step, name)}
            />
            <IconButton
              icon="Minus"
              label={t('HAVOK_MassEdit_Step_Remove_TT')}
              onclick={() => form.steps.splice(index, 1)}
            />
          </div>
          {#if step.field}
            <div class="line">
              <div class="how">
                <Select
                  value={step.operator}
                  options={operatorOptions(field?.operators ?? [step.operator])}
                  label={t('HAVOK_MassEdit_Step_Operator')}
                  tip={operatorTip(step.operator)}
                  onselect={(operator) => void (step.operator = operator as BehaviorStepOperator)}
                />
              </div>
              {@render value(step, field)}
            </div>
          {/if}
        </div>
      {/each}
      <div>
        <Button tip={t('HAVOK_MassEdit_Step_Add_TT')} onclick={() => form.addStep()}>
          {t('HAVOK_MassEdit_Step_Add')}
        </Button>
      </div>
    </Section>

    {const title = $derived(t('HAVOK_MassEdit_Changes_Header'))}
    <Section
      {title}
      tip={t('HAVOK_MassEdit_Changes_Header_TT')}
      fill={!!plan?.changes && form.showPlan}
      bind:open={form.showPlan}
    >
      {#if applied}
        <p role="status">{t('HAVOK_MassEdit_Applied', applied.objects, applied.files)}</p>
        <p>{t('HAVOK_MassEdit_Applied_Save')}</p>
        <p>{t('HAVOK_MassEdit_Applied_Find_Again')}</p>
      {:else if found.isStale}
        <p class="warning">{t('HAVOK_MassEdit_Matches_Data_Stale')}</p>
      {:else if !wanted.length}
        <p>{t('HAVOK_MassEdit_Changes_No_Steps')}</p>
      {:else if plan}
        <p role="status">{t('HAVOK_MassEdit_Changes_Summary', plan.changes, plan.objects, plan.files)}</p>
        {#if plan.unchanged}<p>{t('HAVOK_MassEdit_Changes_Unchanged', plan.unchanged)}</p>{/if}
        {#if plan.bound}<p class="warning">{t('HAVOK_MassEdit_Changes_Bound', plan.bound)}</p>{/if}
        {#if plan.skipped}
          <p class="warning">{t('HAVOK_MassEdit_Changes_Skipped', plan.skipped)}</p>
          <div class="skips">
            <Tree
              source="behavior/mass-edit/skips"
              args={{ ...of, tool: 'MassEdit', id: plan.id, open: form.openSkips }}
              label={t('HAVOK_MassEdit_Changes_Skipped', plan.skipped)}
              row={skip}
              multiple={false}
              ontoggle={toggle}
            />
          </div>
        {/if}
        {#if isOther}<p class="warning">{t('HAVOK_MassEdit_Changes_Stale')}</p>{/if}
        <div>
          <Button
            primary
            disabled={!planned.isReady || isOther || !plan.changes}
            tip={t('HAVOK_MassEdit_Apply_TT')}
            onclick={apply}
          >
            {t('HAVOK_MassEdit_Apply')}
          </Button>
        </div>
        {#if plan.changes && form.showPlan}
          <Found
            source="behavior/mass-edit/changes"
            of={{ ...of, tool: 'MassEdit' }}
            id={plan.id}
            label={title}
            bind:filter={form.planFilter}
          />
        {/if}
      {/if}
    </Section>
  {/if}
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

  .how {
    display: flex;
    flex: 0 0 30%;
    min-width: 0;
  }

  .skips {
    display: flex;
    flex-direction: column;
    height: 8rem;
  }
</style>
