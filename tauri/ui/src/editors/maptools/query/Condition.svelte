<script lang="ts">
  import { Combo, Select, TextField, t } from '$lib/kit'
  import { comparisons, comparisonLabel, searchText as s } from './shared.svelte'
  import type { MapCondition as Condition, MapComparison as Comparison } from '../../../bindings/ed-maptools/query'
  import { useMaps } from '../../map/ui/shared.svelte'
  let { value, change }: { value: Condition; change: (patch: Partial<Condition>) => void } = $props()
  const { api, view } = useMaps()
  async function options() {
    const { objects } = await api.call('map/selection', { view: view.view })
    if (!objects.length) return []
    const { rows } = await api.call('props/rows', {
      target: { source: 'map/entity', objects: objects.slice(0, 1) },
      open: [],
    })
    return rows
      .filter((row) => !['Group', 'List'].includes(row.widget.kind))
      .map((row) => ({ value: row.path, label: row.path === row.label ? row.path : row.path + ' · ' + row.label }))
  }
</script>

<div class="conditions">
  <Combo
    value={value.field}
    label={s('Field')}
    placeholder={s('Field')}
    {options}
    typed={(text) => ({ value: text, label: text })}
    onselect={(field) => change({ field })}
  />
  <div class="values">
    <Select
      label={t('MAP_Query_Comparison')}
      value={value.comparison}
      options={comparisons.map((c) => ({ value: c, label: comparisonLabel(c) }))}
      onselect={(v) => change({ comparison: v as Comparison })}
    />
    <TextField label={s('Value')} placeholder={s('Value')} value={value.value} oncommit={(v) => change({ value: v })} />
    {#if value.comparison === 'Between'}
      <TextField
        label={t('MAP_Query_Bound')}
        placeholder={t('MAP_Query_Bound')}
        value={value.value2}
        oncommit={(value2) => change({ value2 })}
      />
    {/if}
  </div>
</div>

<style>
  .conditions {
    display: grid;
    gap: 0.25rem;
    min-width: 0;
  }
  .values {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem;
  }
  .values > :global(*) {
    flex: 1 1 4rem;
  }
</style>
