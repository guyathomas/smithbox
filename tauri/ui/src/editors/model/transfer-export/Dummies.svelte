<!-- Selects dummies by their reference IDs, and changes these (`ModelDummyTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, ErrorPanel, finishEdits, NumberField, Section, Select, t, TextField, tooltip } from '$lib/kit'
  import { isOf, run, useModels } from '../ui/shared.svelte'
  import Page from './Page.svelte'
  import { formsOf, wholeNumber, wrongNumber } from './state.svelte'

  const { api, view, shared } = useModels()
  const form = $derived(formsOf(api.id, view.view).dummies)
  const outdated = (event: Parameters<typeof isOf>[0]) =>
    isOf(event, api.id, view.view) || (event.kind === 'doc-changed' && event.project === api.id)

  const answer = resource(() => api.call('model/dummies/state', { view: view.view, ids: form.select }), { outdated })
  const dummies = $derived(answer.value)

  async function select(ids: string) {
    await api.call('model/dummies/select', { view: view.view, ids })
    shared.wanted[view.view] = true
  }

  const wrongValue = $derived(wrongNumber(form.value))
  const changeOf = () => ({
    view: view.view,
    targets: form.targets,
    operation: form.operation,
    value: wholeNumber(form.value) ?? 0,
  })
  const plan = resource(async () => (wrongValue ? null : await api.call('model/dummies/plan', changeOf())), {
    outdated,
  })
  const planned = $derived(plan.value)

  function apply() {
    // With the mouse the last field may not have been left yet. Rust refuses what can't be done
    finishEdits()
    if (!wrongNumber(form.value)) run(api.call('model/dummies/change', changeOf()))
  }

  const scopes = { Selected: 'MODEL_Dummy_Tool_Scope_Selected', WithIds: 'MODEL_Dummy_Tool_Scope_Query' } as const
  const operations = { Offset: 'MODEL_Dummy_Tool_Operation_Offset', Set: 'MODEL_Dummy_Tool_Operation_Set' } as const
</script>

<Page hint={t('MODEL_Dummy_Tool_Hint')}>
  {#if answer.error}<ErrorPanel error={answer.error} compact />{/if}
  {#if dummies === null || dummies?.count === 0}
    <p>{t(dummies ? 'MODEL_Dummy_Tool_No_Dummies' : 'MODEL_Dummy_Tool_No_Model')}</p>
  {:else if dummies}
    <Section title={t('MODEL_Dummy_Tool_Select_Header')} tip={t('MODEL_Dummy_Tool_Select_Header_TT')}>
      <TextField
        value={form.select}
        oncommit={(ids) => void (form.select = ids)}
        label={t('MODEL_Dummy_Tool_Select_Header')}
        {@attach tooltip(t('MODEL_Dummy_Tool_Query_TT'))}
        placeholder="220, 200-299"
      />
      <div class="buttons">
        <Button
          disabled={dummies.matching === 0}
          onclick={() => run(select(form.select))}
          tip={t('MODEL_Dummy_Tool_Select_Query_TT')}
        >
          {t('MODEL_Dummy_Tool_Select_Query', dummies.matching)}
        </Button>
        <Button
          disabled={dummies.selected === 0}
          onclick={() => run(select(dummies.selectedIds.join(', ')))}
          tip={t('MODEL_Dummy_Tool_Select_Same_TT')}
        >
          {t('MODEL_Dummy_Tool_Select_Same')}
        </Button>
      </div>
    </Section>
    <Section title={t('MODEL_Dummy_Tool_Change_Header')} tip={t('MODEL_Dummy_Tool_Change_Header_TT')}>
      <Select
        value={form.scope}
        options={Object.entries(scopes).map(([value, key]) => ({ value, label: t(key, dummies.selected) }))}
        onselect={(scope) => void (form.scope = scope as 'Selected')}
        label={t('MODEL_Dummy_Tool_Change_Header')}
        tip={t(`${scopes[form.scope]}_TT`)}
      />
      {#if form.scope === 'WithIds'}
        <TextField
          value={form.ids}
          oncommit={(ids) => void (form.ids = ids)}
          label={t('MODEL_Dummy_Tool_Scope_Query')}
          {@attach tooltip(t('MODEL_Dummy_Tool_Query_TT'))}
          placeholder="220, 200-299"
        />
      {/if}
      <div class="inputs">
        <Select
          value={form.operation}
          options={Object.entries(operations).map(([value, key]) => ({ value, label: t(key) }))}
          onselect={(operation) => void (form.operation = operation as 'Offset')}
          label={t('MODEL_Dummy_Tool_Change_Header')}
          tip={t(`${operations[form.operation]}_TT`)}
        />
        <NumberField
          value={form.value}
          oncommit={(value) => void (form.value = value)}
          error={wrongValue}
          label={t(operations[form.operation])}
          {@attach tooltip(t(`MODEL_Dummy_Tool_Value_${form.operation}_TT`))}
        />
      </div>
      {#if planned && planned.targets === 0}
        <p>{t('MODEL_Dummy_Tool_No_Targets')}</p>
      {:else if planned}
        {const examples = $derived(planned.examples.map(([from, to]) => `${from} → ${to}`).join(', ') || '-')}
        <p>{t('MODEL_Dummy_Tool_Preview', planned.changes, planned.targets, examples)}</p>
        {#if planned.outOfRange}<p class="warning">{t('MODEL_Dummy_Tool_Out_Of_Range', planned.outOfRange)}</p>{/if}
        {#if planned.shared}<p>{t('MODEL_Dummy_Tool_Shared', planned.shared)}</p>{/if}
      {/if}
      {#if plan.error}<ErrorPanel error={plan.error} compact />{/if}
      <div>
        <Button
          primary
          disabled={!planned?.changes || planned.outOfRange > 0}
          onclick={apply}
          tip={t('MODEL_Dummy_Tool_Apply_TT')}
        >
          {t('MODEL_Dummy_Tool_Apply', planned?.changes ?? 0)}
        </Button>
      </div>
    </Section>
  {/if}
</Page>
