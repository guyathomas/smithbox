<script lang="ts">
  import { useProject, type ListRow } from '$lib/api'
  import { Button, Checkbox, SearchField, Section, Select, t, tooltip, VirtualList } from '$lib/kit'
  import type {
    BehaviorMergeChoice,
    BehaviorMergeKind,
    BehaviorMergeReview,
    BehaviorMergeScope,
  } from '../../../bindings/ed-havok/merge'
  import type { MergeForm } from './form.svelte'

  let { form, plan, file }: { form: MergeForm; plan: BehaviorMergeReview; file: string } = $props()
  const api = useProject()
  const disabled = $derived(form.running || plan.stale)
  const labels: Record<BehaviorMergeKind, string> = {
    Add: 'Add names',
    Field: 'Fields',
    Conflict: 'Conflicts',
    Insert: 'Inserts',
    Restore: 'Restorations',
    Remove: 'Removals',
    Reorder: 'Order',
  }
  const modes = $derived([
    { value: 'Default', label: t('HAVOK_Merge_Strategy_Ask') },
    { value: 'Ours', label: t('HAVOK_Merge_Strategy_PreferOurs') },
    { value: 'Theirs', label: t('HAVOK_Merge_Strategy_PreferTheirs') },
  ])
  const groups = $derived([
    { value: 'All', label: t('HAVOK_Merge_Show_All') },
    { value: 'Unresolved', label: `Unresolved (${plan.unresolved})` },
    { value: 'Selected', label: t('HAVOK_Merge_Show_Applied') },
    ...plan.groups.map(({ group, count, chosen }) => ({
      value: group,
      label: `${labels[group]} (${chosen}/${count})`,
    })),
  ])
  const group = $derived(plan.groups.find((item) => item.group === form.filter)?.group)
  const sides = $derived([
    { value: 'Default', label: 'Inherit' },
    { value: 'Ours', label: t('HAVOK_Merge_Choice_Ours') },
    { value: 'Theirs', label: t('HAVOK_Merge_Choice_Theirs') },
  ])
  function choose(scope: BehaviorMergeScope, choice: BehaviorMergeChoice) {
    const review = plan.id
    return form.act(async () => {
      await api.call('behavior/merge/choose', { review, scope, choice })
    })
  }
  function apply() {
    const id = plan.id
    const target = file
    return form.act(async () => {
      form.result = await form.wait(api.startTask('behavior/merge/apply', id))
      form.resultFile = target
    })
  }
</script>

{#snippet line({ id, cells }: ListRow)}
  {const [
    kind = '',
    owner = '',
    path = '',
    base = '',
    ours = '',
    theirs = '',
    effective = '',
    pick = '',
    item = '',
    rule = '',
  ] = $derived(cells)}
  <span class="row">
    <span class={['status kit-cut', { warning: effective === 'Default' }]} {@attach tooltip(`${kind} · ${rule}`)}>
      {kind}
    </span>
    <span class="kit-cut name" {@attach tooltip(`${owner}\n${path}`)}>
      {owner}
      {#if path}<span class="hint">· {path}</span>{/if}
    </span>
    {#each [base, ours, theirs] as value, i (i)}
      <span class="kit-cut value" dir="auto" {@attach tooltip({ text: value, wide: true })}>{value}</span>
    {/each}
    {#if rule === 'Conflict'}
      <Select
        value={item}
        options={sides}
        {disabled}
        label={`All conflicts in ${owner}`}
        onselect={(choice) => choose({ kind: 'Owner', row: id }, choice as BehaviorMergeChoice)}
      />
      <Select
        value={pick}
        options={sides}
        {disabled}
        label={`Conflict in ${owner} · ${path}`}
        onselect={(choice) => choose({ kind: 'Field', row: id }, choice as BehaviorMergeChoice)}
      />
    {:else if rule === 'Automatic'}
      <span class="hint automatic">{t('HAVOK_Merge_Theirs_Only')}</span>
    {:else}
      <span class="automatic">
        <Checkbox
          checked={effective === 'Theirs'}
          {disabled}
          target={id}
          label={`${kind} ${owner} ${path}`}
          onchange={(take, row) => choose({ kind: 'Field', row }, take ? 'Theirs' : 'Ours')}
        >
          Include
        </Checkbox>
      </span>
    {/if}
    <span class={['kit-cut', { warning: effective === 'Default' }]}>{effective === 'Default' ? '?' : effective}</span>
  </span>
{/snippet}

<Section title={t('HAVOK_Tool_Results_Header')} tip={t('HAVOK_Merge_Results_Header_TT')} fill={!!plan.actions}>
  {#if plan.stale}<p class="warning">{t('HAVOK_Merge_Stale')}</p>{/if}
  <p role="status">
    {plan.chosen} of {plan.actions} changes selected · {plan.unresolved} of {plan.conflicts} conflicts unresolved
  </p>
  {#if plan.notes.length}
    <details>
      <summary>{t('HAVOK_Merge_Notes', plan.notes.length)}</summary>
      {#each plan.notes as note, i (i)}<p class="warning">{note}</p>{/each}
    </details>
  {/if}
  {#if plan.actions}
    <div class="buttons">
      <Select
        value={plan.strategy}
        options={modes}
        {disabled}
        label="Conflict strategy"
        tip={t('HAVOK_Merge_Strategy_TT')}
        onselect={(choice) => choose({ kind: 'Strategy' }, choice as BehaviorMergeChoice)}
      />
      <Button
        primary
        disabled={disabled || !!plan.unresolved || !plan.chosen}
        onclick={apply}
        tip={t(
          plan.stale
            ? 'HAVOK_Merge_Apply_Stale_TT'
            : plan.unresolved
              ? 'HAVOK_Merge_Apply_Unresolved_TT'
              : 'HAVOK_Merge_Apply_TT',
        )}
      >
        {t('HAVOK_Merge_Apply')}
      </Button>
    </div>
    <div class="buttons">
      <Select
        value={form.filter}
        options={groups}
        label="Show changes"
        onselect={(filter) => void (form.filter = filter as MergeForm['filter'])}
      />
      {#if group && group !== 'Add' && group !== 'Field' && group !== 'Conflict'}
        <Button {disabled} onclick={() => group && choose({ kind: 'All', group }, 'Theirs')}>
          Include all {labels[group].toLowerCase()}
        </Button>
        <Button {disabled} onclick={() => group && choose({ kind: 'All', group }, 'Ours')}>
          Exclude all {labels[group].toLowerCase()}
        </Button>
        <Button {disabled} onclick={() => group && choose({ kind: 'All', group }, 'Default')}>Reset</Button>
      {/if}
    </div>
    <SearchField
      value={form.text}
      exact={false}
      placeholder={t('HAVOK_Changes_Filter_Hint')}
      onfilter={(text) => void (form.text = text)}
    />
    <div class="scroll">
      <div class="grid">
        <div class="row head" aria-hidden="true">
          <span>Kind</span>
          <span>{t('HAVOK_Merge_Column_Field')}</span>
          <span>{t('HAVOK_Merge_Column_Base')}</span>
          <span>{t('HAVOK_Merge_Column_Ours')}</span>
          <span>{t('HAVOK_Merge_Column_Theirs')}</span>
          <span>Object</span><span>Field</span><span>{t('HAVOK_Merge_Column_Take')}</span>
        </div>
        <VirtualList
          source="behavior/merge/rows"
          label={t('HAVOK_Tool_Results_Header')}
          row={line}
          multiple={false}
          args={{
            review: plan.id,
            group: group ?? null,
            text: form.text,
            unresolved: form.filter === 'Unresolved',
            selected: form.filter === 'Selected',
          }}
        >
          {#snippet empty()}<p>{t('HAVOK_Merge_None_Shown')}</p>{/snippet}
        </VirtualList>
      </div>
    </div>
  {:else}
    <p class="hint">{t('HAVOK_Merge_Nothing')}</p>
  {/if}
</Section>

<style>
  .scroll {
    flex: 1 0 16rem;
    overflow-x: auto;
    display: flex;
    min-height: 0;
  }
  .grid {
    min-width: 58rem;
    display: flex;
    flex: 1;
    flex-direction: column;
  }
  .row {
    display: grid;
    align-items: center;
    flex: 1;
    min-width: 0;
    grid-template-columns: 5.5rem minmax(10rem, 2fr) repeat(3, minmax(6rem, 1fr)) repeat(2, 6.25rem) 4rem;
    gap: 0.45rem;
  }
  .head {
    color: var(--kit-muted);
    flex: none;
    padding: 0.4rem;
  }
  .automatic {
    grid-column: span 2;
  }
  .value {
    font-variant-numeric: tabular-nums;
  }
  details {
    max-height: 10rem;
    overflow: auto;
  }
</style>
