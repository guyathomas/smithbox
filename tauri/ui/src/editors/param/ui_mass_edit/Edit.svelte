<!-- What to do to the rows that were found, with every change before it is made. -->
<script lang="ts">
  import { SvelteSet } from 'svelte/reactivity'
  import { resource, useProject } from '$lib/api'
  import { Button, Combo, confirm, IconButton, Select, t, TextField, tooltip } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type {
    FoundRows as Found,
    MassEditAction,
    MassEditOperator,
    MassEditStep,
    StructuredState,
  } from '../../../bindings/ed-param/ui_mass_edit'
  import FoundRows from './FoundRows.svelte'
  import Section from './Section.svelte'
  import { isSameSteps, newStep, type MassEditPage } from './state.svelte'
  import { operators, valuesOf } from './texts'

  interface Props {
    page: MassEditPage
    now: StructuredState
    isStale: boolean
    /** What is shown is about to be replaced. */
    busy: boolean
    run: (act: () => Promise<StructuredState | null>) => Promise<void>
  }

  let { page, now, isStale, busy, run }: Props = $props()

  const api = useProject()
  const view = useView()
  const found = $derived(now.found)
  const plan = $derived(now.plan)

  const id = $derived(found?.id)
  const answer = resource(
    async () =>
      id === undefined
        ? undefined
        : await api.call('param/structured/fields', { view: view.view, of: { kind: 'Found' } }),
    { outdated: ({ kind }) => kind === 'settings-changed' || kind === 'locale-changed' },
  )
  const fields = $derived(new Map(answer.value?.fields.map((field) => [field.field, field])))
  const sources = $derived([...fields.values()].map(({ field, label }) => ({ value: field, label })))
  const targets = $derived(sources.filter(({ value }) => fields.get(value)?.kind !== 'Unsupported'))
  const allowed = (field: string): MassEditOperator[] => {
    const kind = fields.get(field)?.kind
    return answer.value?.operators.find(([of]) => of === kind)?.[1] ?? []
  }
  const typeOf = (field: string) => {
    const name = fields.get(field)?.typeName
    return name && t('PARAM_StructuredMassEdit_Field_Type_TT', name)
  }

  function pick(step: MassEditStep, field: string) {
    Object.assign(step, { field, value: '', value2: '' })
    const [first] = allowed(field)
    if (first && !allowed(field).includes(step.operator)) step.operator = first
  }

  function change(step: MassEditStep, operator: MassEditOperator) {
    // A field's name or a second value isn't one for another operation
    if (step.operator === 'CopyField' || operator === 'CopyField') step.value = ''
    Object.assign(step, { operator, value2: '' })
  }

  const steps = $derived($state.snapshot(page.steps))
  const isPlanned = $derived(!!plan && isSameSteps(plan.steps, steps))

  /** What was last asked for, as steps that aren't filled in give no plan. */
  let asked = ''
  $effect(() => {
    // One at a time, or an older one could be the last to arrive
    if (busy || page.action !== 'Edit' || !found?.rows || now.applied || isPlanned) return
    const about = JSON.stringify([found.id, steps])
    if (about === asked) return
    asked = about
    void run(() => api.call('param/structured/plan', { view: view.view, steps }))
  })

  const blocked = $derived.by(() => {
    if (isStale) return t('PARAM_StructuredMassEdit_Changes_Stale')
    return (busy || !isPlanned) && t('PARAM_StructuredMassEdit_Changes_Outdated')
  })
  const apply = (plan: number) => run(() => api.call('param/structured/apply', { view: view.view, plan }))

  async function remove({ id, rows, params }: Found) {
    const yes = await confirm({
      title: t('PARAM_StructuredMassEdit_Delete_Confirm_Title'),
      text: t('PARAM_StructuredMassEdit_Delete_Confirm', rows, params),
      accept: t('PARAM_StructuredMassEdit_Delete'),
      cancel: t('PARAM_StructuredMassEdit_Cancel'),
      danger: true,
    })
    if (yes) await run(() => api.call('param/structured/delete', { view: view.view, found: id }))
  }

  /** The reasons whose rows are shown. */
  const opened = new SvelteSet<string>()
  const toggle = (reason: string) => void (opened.delete(reason) || opened.add(reason))

  const actions: Record<MassEditAction, string> = {
    Edit: 'PARAM_StructuredMassEdit_Action_Edit_Name',
    Delete: 'PARAM_StructuredMassEdit_Action_Delete_Name',
  }
</script>

{#snippet applied()}
  {#if now.applied}
    <p role="status">
      {t(
        now.applied.action === 'Delete' ? 'PARAM_StructuredMassEdit_Deleted' : 'PARAM_StructuredMassEdit_Applied',
        now.applied.count,
      )}
    </p>
    <p>{t('PARAM_StructuredMassEdit_Applied_Find_Again')}</p>
  {/if}
{/snippet}

{#if !found}
  <p class="none">{t('PARAM_StructuredMassEdit_Edit_No_Matches')}</p>
{:else}
  <Section title={t('PARAM_StructuredMassEdit_Action_Header')} tip={t('PARAM_StructuredMassEdit_Action_Header_TT')}>
    <!-- They are in the other tab -->
    <p>{t('PARAM_StructuredMassEdit_Matches', found.rows, found.params)}</p>
    <Select
      value={page.action}
      options={Object.entries(actions).map(([value, key]) => ({ value, label: t(key) }))}
      onselect={(action) => void (page.action = action as MassEditAction)}
      label={t('PARAM_StructuredMassEdit_Action_Header')}
      tip={t('PARAM_StructuredMassEdit_Action_Header_TT')}
    />
  </Section>

  {#if page.action === 'Delete'}
    <Section
      title={t('PARAM_StructuredMassEdit_Deletions_Header')}
      tip={t('PARAM_StructuredMassEdit_Deletions_Header_TT')}
    >
      {#if now.applied}
        {@render applied()}
      {:else if !found.rows}
        <p>{t('PARAM_StructuredMassEdit_Delete_Nothing')}</p>
      {:else}
        <p>{t('PARAM_StructuredMassEdit_Delete_Summary', found.rows, found.params)}</p>
        {#if isStale}<p class="warning">{t('PARAM_StructuredMassEdit_Changes_Stale')}</p>{/if}
        <div>
          <Button
            disabled={isStale ? t('PARAM_StructuredMassEdit_Changes_Stale') : busy}
            tip={t('PARAM_StructuredMassEdit_Delete_TT')}
            onclick={() => remove(found)}
          >
            {t('PARAM_StructuredMassEdit_Delete')}
          </Button>
        </div>
      {/if}
    </Section>
  {:else if found.rows}
    <Section title={t('PARAM_StructuredMassEdit_Steps_Header')} tip={t('PARAM_StructuredMassEdit_Steps_Header_TT')}>
      {#each page.steps as step, index (step)}
        {const { hints, tip } = $derived(valuesOf(step.operator))}
        <div class="part">
          <div class="line">
            <Combo
              value={step.field}
              options={targets}
              onselect={(field) => pick(step, field)}
              label={t('PARAM_StructuredMassEdit_Pick_Field')}
              placeholder={t('PARAM_StructuredMassEdit_Pick_Field')}
              tip={[t('PARAM_StructuredMassEdit_Step_Field_TT'), typeOf(step.field)].filter(Boolean).join('\n')}
            />
            <IconButton
              icon="Minus"
              label={t('PARAM_StructuredMassEdit_Step_Remove_TT')}
              onclick={() => page.steps.splice(index, 1)}
            />
          </div>
          {#if step.field}
            <div class="line">
              <div class="how">
                <Select
                  value={step.operator}
                  options={allowed(step.field).map((operator) => ({ value: operator, label: t(operators[operator]) }))}
                  text={t(operators[step.operator])}
                  onselect={(operator) => change(step, operator as MassEditOperator)}
                  label={t('PARAM_StructuredMassEdit_Operator')}
                  tip={t(`${operators[step.operator]}_TT`)}
                />
              </div>
              {#if step.operator === 'CopyField'}
                <Combo
                  value={step.value}
                  options={sources}
                  onselect={(field) => void (step.value = field)}
                  label={t('PARAM_StructuredMassEdit_Step_Source_TT')}
                  placeholder={t('PARAM_StructuredMassEdit_Pick_Field')}
                  tip={[t('PARAM_StructuredMassEdit_Step_Source_TT'), typeOf(step.value)].filter(Boolean).join('\n')}
                />
              {:else}
                {#each hints as hint, at (at)}
                  {const key = at ? 'value2' : 'value'}
                  <TextField
                    value={step[key]}
                    oncommit={(text) => void (step[key] = text)}
                    label={t(hint)}
                    placeholder={t(hint)}
                    {@attach tooltip(t(tip))}
                  />
                {/each}
              {/if}
            </div>
          {/if}
        </div>
      {/each}
      <div>
        <Button tip={t('PARAM_StructuredMassEdit_Step_Add_TT')} onclick={() => void page.steps.push(newStep())}>
          {t('PARAM_StructuredMassEdit_Step_Add')}
        </Button>
      </div>
    </Section>

    <Section
      title={t('PARAM_StructuredMassEdit_Changes_Header')}
      tip={t('PARAM_StructuredMassEdit_Changes_Header_TT')}
      bind:open={page.showChanges}
    >
      {#if now.applied}
        {@render applied()}
      {:else if !plan}
        <p>{t('PARAM_StructuredMassEdit_Changes_No_Steps')}</p>
      {:else}
        <p role="status">
          {t('PARAM_StructuredMassEdit_Changes_Summary', plan.changes, plan.rows, plan.params)}
        </p>
        {#if plan.unchanged}<p>{t('PARAM_StructuredMassEdit_Changes_Unchanged', plan.unchanged)}</p>{/if}
        {#if plan.skipped}
          <p class="warning">{t('PARAM_StructuredMassEdit_Changes_Skipped', plan.skipped)}</p>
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
              <FoundRows source="param/structured/matches" label={reason} args={{ skipped, plan: plan.id }} />
            {/if}
          {/each}
        {/if}
        {#if isStale}<p class="warning">{t('PARAM_StructuredMassEdit_Changes_Stale')}</p>{/if}
        <div>
          <Button
            primary
            disabled={blocked || !plan.changes}
            tip={t('PARAM_StructuredMassEdit_Apply_TT')}
            onclick={() => apply(plan.id)}
          >
            {t('PARAM_StructuredMassEdit_Apply')}
          </Button>
        </div>
        {#if plan.changes && page.showChanges}
          <FoundRows
            source="param/structured/changes"
            label={t('PARAM_StructuredMassEdit_Changes_Header')}
            args={{ plan: plan.id }}
            bind:filter={page.changeFilter}
          />
        {/if}
      {/if}
    </Section>
  {/if}
{/if}

<style>
  .none {
    margin: 0.4rem 0.5rem;
  }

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
