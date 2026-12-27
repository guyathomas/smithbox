<!-- A field, how its value is compared, and with what. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { Select, t, TextField, tooltip } from '$lib/kit'
  import type { MapComparison, MapCondition } from '../../../bindings/ed-maptools/query'
  import FieldInput from './FieldInput.svelte'
  import { comparisonOptions, comparisonTip } from './texts'

  interface Props {
    condition: MapCondition
    /** After one of the texts was left with another one. */
    oncommit?: () => void
    fieldPlaceholder?: string
    placeholder?: string
    /** After the field. */
    children?: Snippet
  }

  let { condition, oncommit, fieldPlaceholder, placeholder, children }: Props = $props()

  const isBetween = $derived(condition.comparison === 'Between')
  const label = $derived(t(isBetween ? 'MAP_SearchTool_Value_Low_Hint' : 'MAP_SearchTool_Value'))
  const tip = $derived(t(isBetween ? 'MAP_SearchTool_Value_Between_TT' : 'MAP_SearchTool_Value_TT'))

  function commit(key: 'field' | 'value' | 'value2', text: string) {
    condition[key] = text
    oncommit?.()
  }
</script>

<div class="line">
  <FieldInput value={condition.field} placeholder={fieldPlaceholder} oncommit={(text) => commit('field', text)} />
  {@render children?.()}
</div>
<div class="line">
  <div class="how">
    <Select
      value={condition.comparison}
      options={comparisonOptions()}
      onselect={(comparison) => void (condition.comparison = comparison as MapComparison)}
      label={t('MAPQRY_Comparison')}
      tip={comparisonTip(condition.comparison)}
    />
  </div>
  <TextField
    value={condition.value}
    oncommit={(text) => commit('value', text)}
    {label}
    placeholder={isBetween ? label : placeholder}
    {@attach tooltip({ text: tip, wide: true })}
  />
  {#if isBetween}
    <TextField
      value={condition.value2}
      oncommit={(text) => commit('value2', text)}
      label={t('MAP_SearchTool_Value_High_Hint')}
      placeholder={t('MAP_SearchTool_Value_High_Hint')}
      {@attach tooltip(tip)}
    />
  {/if}
</div>

<style>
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
