<!-- What to do with what was found, with every change before it is made. -->
<script lang="ts">
  import { SvelteSet } from 'svelte/reactivity'
  import { useProject } from '$lib/api'
  import { Button, confirm, finishEdits, IconButton, NumberField, Select, t, TextField, tooltip } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type {
    GparamMassEditAction,
    GparamMassEditFound,
    GparamMassEditState,
    GparamPlanned,
    GparamStepField,
    GparamStepOperator,
  } from '../../../bindings/ed-gparam/search_massedit'
  import Found from './Found.svelte'
  import Section from './Section.svelte'
  import { isSame, operatorsOf, type MassEditForm, type StepInput } from './state.svelte'
  import { actions, countOf, operators, optionsOf, stepFields, stepFieldTip } from './texts'

  interface Props {
    form: MassEditForm
    now: GparamMassEditState
    isStale: boolean
    call: (act: () => Promise<unknown>) => Promise<void>
  }

  let { form, now, isStale, call }: Props = $props()

  const api = useProject()
  const view = useView()
  const found = $derived(now.found)
  const plan = $derived(now.plan)
  const target = $derived(found?.query.target)
  /** Fields and groups can only be deleted. */
  const action = $derived(target === 'Values' ? form.action : 'Delete')

  function pick(step: StepInput, field: GparamStepField) {
    if (step.field === field) return
    const possible = operatorsOf(field)
    const operator = possible.includes(step.operator) ? step.operator : possible[0]
    Object.assign(step, { field, operator, value: '' })
  }

  const wanted = $derived(form.edit)
  const isPlanned = $derived(!!plan && isSame(plan.edit, wanted))
  const hasNoSteps = $derived(wanted.kind === 'Edit' && !wanted.steps.length)

  let planning = $state(false)
  /** What was asked for last, or a failure would be tried again and again. */
  let asked = ''
  $effect(() => {
    // One at a time, or an older one could be the last to arrive
    if (planning || form.job.running || action === 'Delete' || !found?.matches || now.applied) return
    if (isPlanned || (hasNoSteps && !plan)) return
    const edit = $state.snapshot(wanted)
    const about = JSON.stringify([found.id, plan?.id, edit])
    if (about === asked) return
    asked = about
    planning = true
    void call(() => api.call('gparam/mass-edit/plan', { view: view.view, edit })).then(() => (planning = false))
  })

  const blocked = $derived(
    isStale
      ? t('GPARAM_MassEditTool_Changes_Stale')
      : form.job.running || planning || (action !== 'Delete' && !isPlanned),
  )

  function apply({ id }: GparamPlanned) {
    // With the mouse the last field may not have been left yet, and then the plan is another
    finishEdits()
    if (isPlanned)
      void form.job.run((options) => api.startTask('gparam/mass-edit/apply', { view: view.view, plan: id }, options))
  }

  async function remove({ id, matches }: GparamMassEditFound) {
    // Fields and groups take their values with them
    if (target !== 'Values') {
      const yes = await confirm({
        title: t('GPARAM_MassEditTool_Delete_Confirm_Title'),
        text: t(`GPARAM_MassEditTool_Delete_Confirm_${target}`, matches),
        accept: t('GPARAM_MassEditTool_Delete'),
        cancel: t('GPARAM_MassEditTool_Delete_Cancel'),
        danger: true,
      })
      if (!yes) return
    }
    await form.job.run((options) => api.startTask('gparam/mass-edit/delete', { view: view.view, found: id }, options))
  }

  /** The reasons whose values are shown. */
  const opened = new SvelteSet<string>()
  const toggle = (reason: string) => void (opened.delete(reason) || opened.add(reason))
</script>

{#snippet applied()}
  {#if now.applied}
    {const { action, count, stale } = $derived(now.applied)}
    <p role="status">
      {t(
        action === 'Edit'
          ? 'GPARAM_MassEditTool_Applied'
          : action === 'Duplicate'
            ? 'GPARAM_MassEditTool_Duplicated'
            : `GPARAM_MassEditTool_Deleted_${target}`,
        count,
      )}
    </p>
    {#if stale}<p class="warning">{t('GPARAM_MassEditTool_Applied_Stale', stale)}</p>{/if}
    {#if found?.query.scope === 'AllFiles'}
      <p class="warning">{t('GPARAM_MassEditTool_Applied_Save_All', t('EDITOR_Menubar_Action_SaveAll'))}</p>
    {/if}
    <p>{t('GPARAM_MassEditTool_Applied_Find_Again')}</p>
  {/if}
{/snippet}

{#snippet changes(plan: GparamPlanned, title: string)}
  {#if plan.changes && form.showChanges}
    <Found source="gparam/mass-edit/changes" label={title} args={{ id: plan.id }} bind:filter={form.changeFilter} />
  {/if}
{/snippet}

{#if form.job.running && !found}
  <p>{t('GPARAM_MassEditTool_Finding')}</p>
{:else if !found}
  <p>{t('GPARAM_MassEditTool_Edit_No_Matches')}</p>
{:else}
  <Section title={t('GPARAM_MassEditTool_Action_Header')} tip={t('GPARAM_MassEditTool_Action_Header_TT')}>
    <!-- They are in the other tab -->
    <p>{countOf(found)}</p>
    <Select
      value={action}
      options={target === 'Values' ? optionsOf(actions) : optionsOf({ Delete: actions.Delete })}
      onselect={(action) => void (form.action = action as GparamMassEditAction)}
      label={t('GPARAM_MassEditTool_Action_Header')}
      tip={t('GPARAM_MassEditTool_Action_Header_TT')}
    />
  </Section>

  {#if action === 'Delete'}
    <Section title={t('GPARAM_MassEditTool_Deletions_Header')} tip={t('GPARAM_MassEditTool_Deletions_Header_TT')}>
      {#if now.applied}
        {@render applied()}
      {:else if !found.matches}
        <p>{t('GPARAM_MassEditTool_Delete_Nothing')}</p>
      {:else}
        <p>{t(`GPARAM_MassEditTool_Delete_Summary_${target}`, found.matches, found.fields)}</p>
        {#if isStale}<p class="warning">{t('GPARAM_MassEditTool_Changes_Stale')}</p>{/if}
        <div>
          <Button disabled={blocked} tip={t('GPARAM_MassEditTool_Delete_TT')} onclick={() => remove(found)}>
            {t('GPARAM_MassEditTool_Delete')}
          </Button>
        </div>
      {/if}
    </Section>
  {:else if action === 'Duplicate'}
    <Section
      title={t('GPARAM_MassEditTool_Duplicate_Offset_Header')}
      tip={t('GPARAM_MassEditTool_Duplicate_Offset_Header_TT')}
    >
      <NumberField
        value={form.offset}
        oncommit={(text) => void (form.offset = text)}
        error={plan?.problem ?? undefined}
        label={t('GPARAM_MassEditTool_Duplicate_Offset_Header')}
      />
    </Section>
    {const title = $derived(t('GPARAM_MassEditTool_Duplicates_Header'))}
    <Section
      {title}
      tip={t('GPARAM_MassEditTool_Duplicates_Header_TT')}
      fill={!!plan?.changes && form.showChanges}
      bind:open={form.showChanges}
    >
      {#if now.applied}
        {@render applied()}
      {:else if plan?.edit.kind === 'Duplicate' && plan.problem === null}
        <p role="status">{t('GPARAM_MassEditTool_Duplicate_Summary', plan.changes)}</p>
        {#if plan.moved}<p>{t('GPARAM_MassEditTool_Duplicate_Moved', plan.moved)}</p>{/if}
        {#if isStale}<p class="warning">{t('GPARAM_MassEditTool_Changes_Stale')}</p>{/if}
        <div>
          <Button
            primary
            disabled={blocked || !plan.changes}
            tip={t('GPARAM_MassEditTool_Duplicate_TT')}
            onclick={() => apply(plan)}
          >
            {t('GPARAM_MassEditTool_Duplicate')}
          </Button>
        </div>
        {@render changes(plan, title)}
      {/if}
    </Section>
  {:else if found.matches}
    <Section title={t('GPARAM_MassEditTool_Steps_Header')} tip={t('GPARAM_MassEditTool_Steps_Header_TT')}>
      {#each form.steps as step, index (step)}
        <div class="part">
          <div class="line">
            <Select
              value={step.field ?? ''}
              options={(Object.keys(stepFields) as GparamStepField[]).map((value) => ({
                value,
                label: t(stepFields[value]),
              }))}
              onselect={(field) => pick(step, field as GparamStepField)}
              label={t('GPARAM_MassEditTool_Step_Pick_Field')}
              placeholder={t('GPARAM_MassEditTool_Step_Pick_Field')}
              tip={step.field ? stepFieldTip(step.field) : t('GPARAM_MassEditTool_Step_Field_TT')}
            />
            <IconButton
              icon="Minus"
              label={t('GPARAM_MassEditTool_Step_Remove_TT')}
              onclick={() => form.steps.splice(index, 1)}
            />
          </div>
          {#if step.field}
            {const isFactor = $derived(step.operator === 'MultiplyBy' || step.operator === 'DivideBy')}
            {const hint = $derived(t(`GPARAM_MassEditTool_Step_${isFactor ? 'Factor' : 'Value'}_Hint`))}
            {const tip = $derived(t(`GPARAM_MassEditTool_Step_${step.field === 'Value' ? 'Value' : 'Number'}_TT`))}
            <div class="line">
              <div class="how">
                <Select
                  value={step.operator}
                  options={operatorsOf(step.field).map((value) => ({ value, label: t(operators[value]) }))}
                  onselect={(operator) => void (step.operator = operator as GparamStepOperator)}
                  label={t('GPARAM_MassEditTool_Step_Operator')}
                  tip={t(`${operators[step.operator]}_TT`)}
                />
              </div>
              {#if step.operator === 'Set' && step.field === 'Value' && found.choices}
                <Select
                  value={step.value}
                  options={found.choices}
                  text={step.value}
                  onselect={(value) => void (step.value = value)}
                  label={t('GPARAM_MassEditTool_Step_Pick_Value')}
                  placeholder={t('GPARAM_MassEditTool_Step_Pick_Value')}
                  {tip}
                />
              {:else if step.operator !== 'Toggle'}
                <TextField
                  value={step.value}
                  oncommit={(text) => void (step.value = text)}
                  label={hint}
                  placeholder={hint}
                  {@attach tooltip(tip)}
                />
              {/if}
            </div>
          {/if}
        </div>
      {/each}
      <div>
        <Button tip={t('GPARAM_MassEditTool_Step_Add_TT')} onclick={() => form.addStep()}>
          {t('GPARAM_MassEditTool_Step_Add')}
        </Button>
      </div>
    </Section>

    {const title = $derived(t('GPARAM_MassEditTool_Changes_Header'))}
    <Section
      {title}
      tip={t('GPARAM_MassEditTool_Changes_Header_TT')}
      fill={!!plan?.changes && form.showChanges}
      bind:open={form.showChanges}
    >
      {#if now.applied}
        {@render applied()}
      {:else if hasNoSteps}
        <p>{t('GPARAM_MassEditTool_Changes_No_Steps')}</p>
      {:else if plan?.edit.kind === 'Edit'}
        {const skipped = $derived(plan.skips.reduce((sum, { count }) => sum + count, 0))}
        <p role="status">{t('GPARAM_MassEditTool_Changes_Summary', plan.changes, plan.values, plan.fields)}</p>
        {#if plan.unchanged}<p>{t('GPARAM_MassEditTool_Changes_Unchanged', plan.unchanged)}</p>{/if}
        {#if skipped}
          <p class="warning">{t('GPARAM_MassEditTool_Changes_Skipped', skipped)}</p>
          {#each plan.skips as { reason, count }, skipped (reason)}
            {const isOpen = $derived(opened.has(reason))}
            <div>
              <Button
                plain
                icon={isOpen ? 'CaretDown' : 'CaretRight'}
                aria-expanded={isOpen}
                onclick={() => toggle(reason)}
              >
                {reason} ({count})
              </Button>
            </div>
            {#if isOpen}
              <Found source="gparam/mass-edit/changes" label={reason} args={{ skipped, id: plan.id }} />
            {/if}
          {/each}
        {/if}
        {#if isStale}<p class="warning">{t('GPARAM_MassEditTool_Changes_Stale')}</p>{/if}
        <div>
          <Button
            primary
            disabled={blocked || !plan.changes}
            tip={t('GPARAM_MassEditTool_Apply_TT')}
            onclick={() => apply(plan)}
          >
            {t('GPARAM_MassEditTool_Apply')}
          </Button>
        </div>
        {@render changes(plan, title)}
      {/if}
    </Section>
  {/if}
{/if}

<style>
  p {
    margin: 0;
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
</style>
