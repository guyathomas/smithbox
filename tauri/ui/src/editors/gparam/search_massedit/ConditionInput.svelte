<!-- What part of a value is compared, how, and with what. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { Select, t, TextField, tooltip } from '$lib/kit'
  import type { GparamComparison, GparamCondition, GparamRowPart } from '../../../bindings/ed-gparam/search_massedit'
  import { comparisonOptions, comparisonTip, optionsOf, parts } from './texts'

  interface Props {
    condition: GparamCondition
    /** After one of the values was left with another text. */
    oncommit?: () => void
    placeholder?: string
    /** After the choices. */
    children?: Snippet
  }

  let { condition, oncommit, placeholder, children }: Props = $props()

  const isBetween = $derived(condition.comparison === 'Between')
  const label = $derived(t(isBetween ? 'GPARAM_SearchTool_Value_Low_Hint' : 'GPARAM_SearchTool_Value'))
  const tip = $derived(t(isBetween ? 'GPARAM_SearchTool_Value_Between_TT' : 'GPARAM_SearchTool_Value_TT'))

  function commit(key: 'value' | 'value2', text: string) {
    condition[key] = text
    oncommit?.()
  }
</script>

<div class="line">
  <Select
    value={condition.part}
    options={optionsOf(parts)}
    onselect={(part) => void (condition.part = part as GparamRowPart)}
    label={t('GPARAM_SearchTool_Value_Target')}
    tip={t('GPARAM_SearchTool_Value_Target_TT')}
  />
  <Select
    value={condition.comparison}
    options={comparisonOptions()}
    onselect={(comparison) => void (condition.comparison = comparison as GparamComparison)}
    label={t('GPARAM_SearchTool_Comparison')}
    tip={comparisonTip(condition.comparison)}
  />
  {@render children?.()}
</div>
<div class="line">
  <TextField
    value={condition.value}
    oncommit={(text) => commit('value', text)}
    {label}
    placeholder={isBetween ? label : placeholder}
    {@attach tooltip(tip)}
  />
  {#if isBetween}
    <TextField
      value={condition.value2}
      oncommit={(text) => commit('value2', text)}
      label={t('GPARAM_SearchTool_Value_High_Hint')}
      placeholder={t('GPARAM_SearchTool_Value_High_Hint')}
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
</style>
