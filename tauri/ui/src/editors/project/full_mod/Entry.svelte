<script lang="ts">
  import { Select, TextField, t, tooltip } from '$lib/kit'
  import type { ParamResolution } from '../../../bindings/ed-param/merge'
  import type { FullModRow } from '../../../bindings/ed-tools/full_mod'

  let {
    row,
    onchange,
    disabled,
  }: {
    row: Extract<FullModRow, { kind: 'Entry' }>
    onchange: (resolution: ParamResolution) => void
    disabled: boolean
  } = $props()
  const problem = $derived(row.choice.problem)
  const selected = $derived(row.choice.resolution)
  const options = $derived(
    ['Unresolved', 'UseEarlier', 'UseLater', ...(problem.manual ? ['Manual'] : [])].map((value) => ({
      value,
      label: t('PARAM_AutoMerge_ConflictResolution_' + value),
    })),
  )

  function choose(value: string) {
    if (value === 'Manual') onchange({ kind: 'Manual', value: problem.existing })
    if (value === 'Unresolved' || value === 'UseEarlier' || value === 'UseLater') onchange({ kind: value })
  }
</script>

<div class={['entry', { pending: selected.kind === 'Unresolved' }]}>
  <strong>{row.relative}</strong>
  {#if problem.path}<code>{problem.path}</code>{/if}
  <span class="reason">{problem.kind} · {problem.reason}</span>
  <div class="sides">
    {#each [[row.earlier, problem.existing], [problem.source, problem.incoming]] as [folder, text], i (i)}
      <span class="kit-cut" {@attach tooltip(folder ?? '')}>{folder}</span>
      {#if text !== folder}<code>{text}</code>{/if}
    {/each}
  </div>
  <Select
    label={t('PARAM_AutoMerge_ConflictTable_Resolution')}
    {options}
    value={selected.kind}
    {disabled}
    onselect={choose}
  />
  {#if selected.kind === 'Manual'}
    <TextField
      label={t('PARAM_AutoMerge_ConflictTable_Manual_Value')}
      target={row.index}
      {disabled}
      value={selected.value}
      oncommit={(value) => onchange({ kind: 'Manual', value })}
    />
  {/if}
</div>

<style>
  .entry {
    display: grid;
    gap: 0.3rem;
    padding: 0.45rem 0.6rem;
    border-left: 0.2rem solid var(--kit-line);
    overflow-wrap: anywhere;
    min-width: 0;
  }
  .pending {
    border-color: var(--ImGui_Logger_Warning_Color, #d89f4f);
  }
  .reason {
    color: var(--kit-muted);
  }
  .sides {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 0.35rem;
  }
  code {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
