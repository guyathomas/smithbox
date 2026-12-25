<!-- A condition of the older games with its parts below it. -->
<script lang="ts">
  import { NumberField, Select, t, tooltip } from '$lib/kit'
  import type { ExitEdit } from '../../../bindings/ed-fx/edits'
  import type { FxConditionPart } from '../../../bindings/ed-fx/ui_tree'
  import Expression from './Expression.svelte'
  import { readInteger } from './numbers'
  import Numbers from './Numbers.svelte'

  interface Props {
    part: FxConditionPart
    path: number[]
    onset: (edit: ExitEdit) => Promise<unknown>
  }
  let { part, path, onset }: Props = $props()

  const isOperator = $derived(part.kind === 'Compare' || part.kind === 'Logic')
</script>

<div class={['part', { inner: path.length }]}>
  {#if !part.isEditable && part.kind !== 'Not'}
    <span {@attach tooltip(part.parts.length ? t('FX_Inspector_Expr_Fixed_TT') : undefined)}>{part.text}</span>
  {:else if isOperator}
    {const tip = $derived(t(part.kind === 'Compare' ? 'FX_Inspector_Expr_Compare_TT' : 'FX_Inspector_Expr_Logic_TT'))}
    <Select
      value={part.operator ?? ''}
      options={part.operators.map((value) => ({ value, label: value }))}
      label={t('FX_Inspector_Condition_Operator')}
      {tip}
      onselect={(operator) => onset({ kind: 'operator', part: path, operator })}
    />
  {:else if part.kind === 'Not'}
    <span>{t('FX_Inspector_Expr_Not')}</span>
  {:else if part.kind === 'Number'}
    <NumberField
      value={String(part.value ?? 0)}
      label={t('FX_Inspector_Expr_Number')}
      oncommit={async (text) => onset({ kind: 'constant', part: path, value: readInteger(text) })}
    />
  {:else if part.kind === 'Argument'}
    <Numbers
      values={[part.index, part.value ?? 0]}
      label={t('FX_Inspector_Expr_Argument')}
      tip={t('FX_Inspector_Expr_Argument_TT')}
      isInteger
      hasPreview={false}
      onset={([index = 0, unknown = 0]) => onset({ kind: 'argument', part: path, index, unknown })}
    />
  {:else}
    <span>{part.text}</span>
  {/if}
  {#each part.parts as inner, index (index)}
    <Expression part={inner} path={[...path, index]} {onset} />
  {/each}
</div>

<style>
  .part {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  .inner {
    margin-left: 0.9rem;
  }
</style>
