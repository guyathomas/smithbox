<!-- A field, how its value is compared, and with what. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { Select, t, TextField, tooltip } from '$lib/kit'
  import type { ModelComparison, ModelCondition } from '../../../bindings/ed-model/search_massedit'
  import { comparisonOptions, comparisonTip } from './texts'

  interface Props {
    condition: ModelCondition
    /** After one of the texts was left with another one. */
    oncommit?: () => void
    fieldTip: string
    fieldPlaceholder?: string
    placeholder?: string
    /** After the choice. */
    children?: Snippet
  }

  let { condition, oncommit, fieldTip, fieldPlaceholder, placeholder, children }: Props = $props()

  const isBetween = $derived(condition.comparison === 'Between')
  const label = $derived(t(isBetween ? 'MODEL_SearchTool_Value_Low_Hint' : 'MODEL_SearchTool_Value'))
  const tip = $derived(t(isBetween ? 'MODEL_SearchTool_Value_Between_TT' : 'MODEL_SearchTool_Value_TT'))

  function commit(key: 'field' | 'value' | 'value2', text: string) {
    condition[key] = text
    oncommit?.()
  }
</script>

<div class="line">
  <TextField
    value={condition.field}
    oncommit={(text) => commit('field', text)}
    label={t('MODEL_SearchTool_Field')}
    placeholder={fieldPlaceholder}
    {@attach tooltip(fieldTip)}
  />
  {@render children?.()}
</div>
<div class="line">
  <div class="how">
    <Select
      value={condition.comparison}
      options={comparisonOptions()}
      onselect={(comparison) => void (condition.comparison = comparison as ModelComparison)}
      label={t('MODEL_SearchTool_Comparison')}
      tip={comparisonTip(condition.comparison)}
    />
  </div>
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
      label={t('MODEL_SearchTool_Value_High_Hint')}
      placeholder={t('MODEL_SearchTool_Value_High_Hint')}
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
