<!-- What to do with what was found, with every change before it is made. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, Combo, confirm, finishEdits, IconButton, Section, Select, t, TextField, tooltip } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type {
    ModelEditableField,
    ModelMassEditAction,
    ModelMassEditFound,
    ModelMassEditState,
    ModelMassEditStep,
    ModelPlanned,
    ModelStepOperator,
  } from '../../../bindings/ed-model/search_massedit'
  import Found from './Found.svelte'
  import { isSame, type MassEditForm } from './state.svelte'
  import { actions, operatorOptions, operatorTip, optionsOf, valueHints } from './texts'

  interface Props {
    form: MassEditForm
    now: ModelMassEditState
    isStale: boolean
    call: (act: () => Promise<unknown>) => Promise<void>
  }

  let { form, now, isStale, call }: Props = $props()

  const api = useProject()
  const view = useView()
  const found = $derived(now.found)
  const plan = $derived(now.plan)

  const fields = $derived(new Map(found?.fields.map((field) => [field.path, field])))
  const fieldOptions = $derived(
    [...fields.values()].map(({ path, count }) => ({
      value: path,
      label: count === found?.matches ? path : `${path} ${t('MODEL_MassEditTool_Field_Count', count)}`,
    })),
  )
  function pick(step: ModelMassEditStep, path: string) {
    const field = fields.get(path)
    if (field) form.pick(step, field, fields.get(step.field))
  }

  const wanted = $derived(form.plan)
  const isPlanned = $derived(!!plan && isSame(plan.steps, wanted))

  let planning = $state(false)
  /** What was asked for last, or a failure would be tried again and again. */
  let asked = ''
  $effect(() => {
    // One at a time, or an older one could be the last to arrive
    if (planning || form.job.running || form.action === 'Delete' || !found?.matches || now.applied) return
    if (isPlanned || (!wanted.length && !plan)) return
    const about = JSON.stringify([found.id, plan?.id, wanted])
    if (about === asked) return
    asked = about
    planning = true
    const steps = wanted
    void call(() => api.call('model/mass-edit/plan', { view: view.view, steps })).then(() => (planning = false))
  })

  const blocked = $derived(
    isStale
      ? t('MODEL_MassEditTool_Changes_Stale')
      : form.job.running || planning || (form.action === 'Edit' && !isPlanned),
  )

  function apply({ id }: ModelPlanned) {
    // With the mouse the last field may not have been left yet, and then the plan is another
    finishEdits()
    if (isPlanned)
      void form.job.run((options) => api.startTask('model/mass-edit/apply', { view: view.view, plan: id }, options))
  }

  async function remove({ id, matches }: ModelMassEditFound) {
    const yes = await confirm({
      title: t('MODEL_MassEditTool_Delete_Confirm_Title'),
      text: t('MODEL_MassEditTool_Delete_Confirm_Text', matches),
      accept: t('MODEL_MassEditTool_Delete'),
      cancel: t('MODEL_MassEditTool_Delete_Cancel'),
      danger: true,
    })
    if (yes) await call(() => api.call('model/mass-edit/delete', { view: view.view, found: id }))
  }

  /** So many reasons are listed. */
  const MOST = 8
</script>

{#snippet applied()}
  {#if now.applied}
    {const { action, count, stale, skipped, reasons, unloaded } = $derived(now.applied)}
    <p role="status">{t(action === 'Edit' ? 'MODEL_MassEditTool_Applied' : 'MODEL_MassEditTool_Deleted', count)}</p>
    {#if stale}<p class="warning">{t('MODEL_MassEditTool_Applied_Stale', stale)}</p>{/if}
    {#if skipped}
      <p class="warning">{t('MODEL_MassEditTool_Applied_Skipped', skipped)}</p>
      {@render several(reasons)}
    {/if}
    {#if unloaded}
      <p class="warning">
        {t('MODEL_MassEditTool_Applied_Save_All', unloaded, t('EDITOR_Menubar_Action_SaveAll'))}
      </p>
    {/if}
    <p>{t('MODEL_MassEditTool_Applied_Find_Again')}</p>
  {/if}
{/snippet}

{#snippet several(reasons: string[])}
  <ul>
    {#each reasons.slice(0, MOST) as reason (reason)}<li>{reason}</li>{/each}
    {#if reasons.length > MOST}<li>{t('MODEL_MassEditTool_Changes_Skipped_More', reasons.length - MOST)}</li>{/if}
  </ul>
{/snippet}

{#snippet value(step: ModelMassEditStep, field: ModelEditableField | undefined)}
  {const hint = $derived(t(valueHints[field?.kind ?? 'Text']))}
  {#if step.operator === 'Replace'}
    <TextField
      value={step.value}
      oncommit={(text) => void (step.value = text)}
      label={t('MODEL_MassEditTool_Replace_Find_Hint')}
      placeholder={t('MODEL_MassEditTool_Replace_Find_Hint')}
      {@attach tooltip(operatorTip(step.operator))}
    />
    <TextField
      value={step.value2}
      oncommit={(text) => void (step.value2 = text)}
      label={t('MODEL_MassEditTool_Replace_With_Hint')}
      placeholder={t('MODEL_MassEditTool_Replace_With_Hint')}
      {@attach tooltip(operatorTip(step.operator))}
    />
  {:else if field?.kind === 'Enum'}
    <!-- Several flags or a number can be typed -->
    <Combo
      value={step.value}
      options={field.options.map((name) => ({ value: name, label: name }))}
      text={step.value}
      typed={(text) => ({ value: text, label: text })}
      onselect={(value) => void (step.value = value)}
      label={t('MODEL_MassEditTool_Step_Pick_Value')}
      placeholder={t('MODEL_MassEditTool_Step_Pick_Value')}
      tip={t('MODEL_MassEditTool_Step_Enum_TT')}
    />
  {:else if step.operator !== 'Toggle'}
    <TextField
      value={step.value}
      oncommit={(text) => void (step.value = text)}
      label={hint}
      placeholder={hint}
      {@attach tooltip(t('MODEL_MassEditTool_Step_Value_TT'))}
    />
  {/if}
{/snippet}

{#if form.job.running && !found}
  <p>{form.job.info?.message ?? t('MODEL_MassEditTool_Header')}</p>
{:else if !found}
  <p>{t('MODEL_MassEditTool_Edit_No_Matches')}</p>
{:else}
  <Section title={t('MODEL_MassEditTool_Action_Header')} tip={t('MODEL_MassEditTool_Action_Header_TT')}>
    <!-- They are in the other tab -->
    <p>{t('MODEL_MassEditTool_Matches', found.matches, found.models)}</p>
    <Select
      value={form.action}
      options={optionsOf(actions)}
      onselect={(action) => void (form.action = action as ModelMassEditAction)}
      label={t('MODEL_MassEditTool_Action_Header')}
      tip={t('MODEL_MassEditTool_Action_Header_TT')}
    />
    {#if found.unloaded && !now.applied && form.action === 'Edit'}
      <p class="warning">{t('MODEL_MassEditTool_Unloaded_Warning')}</p>
    {/if}
  </Section>

  {#if form.action === 'Delete'}
    <Section title={t('MODEL_MassEditTool_Deletions_Header')} tip={t('MODEL_MassEditTool_Deletions_Header_TT')}>
      {#if now.applied}
        {@render applied()}
      {:else if !found.matches}
        <p>{t('MODEL_MassEditTool_Delete_Nothing')}</p>
      {:else}
        <p>{t('MODEL_MassEditTool_Delete_Summary', found.matches, found.models)}</p>
        <p>{t('MODEL_MassEditTool_Delete_Loaded_Only')}</p>
        {#if isStale}<p class="warning">{t('MODEL_MassEditTool_Changes_Stale')}</p>{/if}
        <div>
          <Button disabled={blocked} tip={t('MODEL_MassEditTool_Delete_TT')} onclick={() => remove(found)}>
            {t('MODEL_MassEditTool_Delete')}
          </Button>
        </div>
      {/if}
    </Section>
  {:else if found.matches}
    <Section title={t('MODEL_MassEditTool_Steps_Header')} tip={t('MODEL_MassEditTool_Steps_Header_TT')}>
      {#each form.steps as step, index (step)}
        {const field = $derived(fields.get(step.field))}
        <div class="part">
          <div class="line">
            <Combo
              value={step.field}
              options={fieldOptions}
              text={step.field}
              onselect={(path) => pick(step, path)}
              label={t('MODEL_MassEditTool_Step_Pick_Field')}
              placeholder={t('MODEL_MassEditTool_Step_Pick_Field')}
              tip={t('MODEL_MassEditTool_Step_Field_TT')}
            />
            <IconButton
              icon="Minus"
              label={t('MODEL_MassEditTool_Step_Remove_TT')}
              onclick={() => form.steps.splice(index, 1)}
            />
          </div>
          {#if step.field}
            <div class="line">
              <div class="how">
                <Select
                  value={step.operator}
                  options={operatorOptions(field?.operators ?? [step.operator])}
                  onselect={(operator) => void (step.operator = operator as ModelStepOperator)}
                  label={t('MODEL_MassEditTool_Step_Operator')}
                  tip={operatorTip(step.operator)}
                />
              </div>
              {@render value(step, field)}
            </div>
          {/if}
        </div>
      {/each}
      <div>
        <Button tip={t('MODEL_MassEditTool_Step_Add_TT')} onclick={() => form.addStep()}>
          {t('MODEL_MassEditTool_Step_Add')}
        </Button>
      </div>
    </Section>

    {const title = $derived(t('MODEL_MassEditTool_Changes_Header'))}
    <Section
      {title}
      tip={t('MODEL_MassEditTool_Changes_Header_TT')}
      fill={!!plan?.changes && form.showChanges}
      bind:open={form.showChanges}
    >
      {#if now.applied}
        {@render applied()}
      {:else if !wanted.length}
        <p>{t('MODEL_MassEditTool_Changes_No_Steps')}</p>
      {:else if plan}
        {const skipped = $derived(plan.skips.reduce((sum, { count }) => sum + count, 0))}
        <p role="status">{t('MODEL_MassEditTool_Changes_Summary', plan.changes, plan.objects, plan.models)}</p>
        {#if plan.unchanged}<p>{t('MODEL_MassEditTool_Changes_Unchanged', plan.unchanged)}</p>{/if}
        {#if skipped}
          <p class="warning">{t('MODEL_MassEditTool_Changes_Skipped', skipped)}</p>
          {@render several(plan.skips.map(({ reason, count }) => `${reason} (${count})`))}
        {/if}
        {#if isStale}<p class="warning">{t('MODEL_MassEditTool_Changes_Stale')}</p>{/if}
        <div>
          <Button
            primary
            disabled={blocked || !plan.changes}
            tip={t('MODEL_MassEditTool_Apply_TT')}
            onclick={() => apply(plan)}
          >
            {t('MODEL_MassEditTool_Apply')}
          </Button>
        </div>
        {#if plan.changes && form.showChanges}
          <Found
            source="model/mass-edit/changes"
            label={title}
            args={{ id: plan.id }}
            bind:filter={form.changeFilter}
          />
        {/if}
      {/if}
    </Section>
  {/if}
{/if}

<style>
  ul {
    margin: 0;
    padding-inline-start: 1.2rem;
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
    flex: 0 0 30%;
    min-width: 0;
  }
</style>
