<!-- The source shown last need not own the most recent change. Let the engine resolve ordering. -->
<script lang="ts">
  import { Select, TextField, t } from '$lib/kit'
  import type { ParamMergeRow, ParamResolution } from '../../../bindings/ed-param/merge'

  let {
    row,
    onchange,
  }: {
    row: ParamMergeRow
    onchange: (index: number, resolution: ParamResolution) => unknown
  } = $props()
  const c = $derived(row.conflict)
  const choice = $derived(c.resolution)
  const value = $derived(choice.kind === 'UseSource' ? String(choice.index) : choice.kind)

  function select(value: string) {
    if (value === 'Manual')
      return onchange(row.index, { kind: 'Manual', value: c.vanilla ?? c.candidates[0]?.value ?? '' })
    if (value === 'Unresolved' || value === 'UseEarlier' || value === 'UseLater')
      return onchange(row.index, { kind: value })
    return onchange(row.index, { kind: 'UseSource', index: Number(value) })
  }
</script>

<div class={['conflict', { pending: !row.resolved, superseded: row.superseded }]}>
  <strong>
    {#if c.kind === 'RowGroup'}{t('PARAM_AutoMerge_ConflictEditor_Group_Path', c.param, c.id)}
    {:else}{c.param} / {c.id}[{c.index}]{/if}
    {c.rowName}
    {#if row.fieldName}
      / <span title={c.field}>{row.fieldName}</span>{/if}
  </strong>
  {#if c.kind === 'FieldValue'}
    <span class="vanilla">
      {t('PARAM_AutoMerge_ConflictTable_Vanilla')} · {c.vanilla ?? t('PARAM_AutoMerge_ConflictEditor_Not_In_Vanilla')}
    </span>
  {/if}
  {#each c.candidates as candidate, index (index)}
    <div class="candidate"><span>{candidate.sources.join(', ')}</span><code>{candidate.value}</code></div>
  {/each}
  {#if row.superseded}
    <span>{t('PARAM_AutoMerge_ConflictEditor_Superseded')}</span>
  {:else}
    <Select
      label={t('PARAM_AutoMerge_ConflictTable_Resolution')}
      {value}
      options={[
        ...['Unresolved', 'UseEarlier', 'UseLater'].map((value) => ({
          value,
          label: t('PARAM_AutoMerge_ConflictResolution_' + value),
        })),
        ...c.candidates.map((candidate, index) => ({
          value: String(index),
          label: t('PARAM_AutoMerge_ConflictResolution_UseSource', candidate.sources.join(', ')),
        })),
        ...(c.kind === 'FieldValue'
          ? [{ value: 'Manual', label: t('PARAM_AutoMerge_ConflictResolution_Manual') }]
          : []),
      ]}
      onselect={select}
    />
    {#if choice.kind === 'Manual'}
      <TextField
        value={choice.value}
        label={t('PARAM_AutoMerge_ConflictTable_Manual_Value')}
        target={row.index}
        error={row.resolved ? undefined : t('PARAM_AutoMerge_ConflictEditor_Invalid_Value', c.field)}
        oncommit={(value, index) => onchange(index, { kind: 'Manual', value })}
      />
    {/if}
  {/if}
</div>

<style>
  .conflict {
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
  .superseded,
  .vanilla {
    opacity: 0.7;
  }
  .candidate {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 0.55rem;
  }
  code {
    white-space: pre-wrap;
  }
</style>
