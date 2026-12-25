<!-- A side of a condition of the newer games: what it is, and its number. -->
<script lang="ts">
  import { NumberField, Select, t, tooltip } from '$lib/kit'
  import type { ExitEdit } from '../../../bindings/ed-fx/edits'
  import type { FxConditionPart } from '../../../bindings/ed-fx/ui_tree'
  import { readInteger, readNumber } from './numbers'

  interface Props {
    part: FxConditionPart
    /** 0 for the left side, 1 for the right. */
    path: number
    label: string
    onset: (edit: ExitEdit) => Promise<unknown>
  }
  let { part, path, label, onset }: Props = $props()

  const kinds = { '-1': 'StateTime', '-4': 'Literal', '-3': 'External', '-2': 'UnkMinus2' }
  const type = $derived(String(part.sideType))
  const options = $derived([
    ...Object.entries(kinds).map(([value, name]) => ({
      value,
      label: t(`FX_Operand_Type_${name}`),
      tip: t(`FX_Operand_Type_${name}_TT`),
    })),
    ...(type in kinds ? [] : [{ value: type, label: t('FX_Operand_Unknown', type) }]),
  ])
  const at = $derived([path])
</script>

<div class="operand">
  <Select
    value={type}
    {options}
    {label}
    onselect={(type) => onset({ kind: 'operand', part: at, operandType: Number(type) })}
  />
  {#if type === '-4'}
    <NumberField
      value={String(part.value ?? 0)}
      label={`${label}: ${t('FX_Operand_Type_Literal')}`}
      oncommit={async (text) => onset({ kind: 'constant', part: at, value: readNumber(text) })}
    />
  {:else if type === '-3'}
    <span {@attach tooltip(t('FX_Inspector_Condition_External_TT'))}>
      <NumberField
        value={String(part.index)}
        label={`${label}: ${t('FX_Operand_Type_External')}`}
        oncommit={async (text) => onset({ kind: 'externalValue', part: at, id: readInteger(text) })}
      />
    </span>
  {/if}
</div>

<style>
  .operand {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(6rem, 1fr));
    gap: 0.3rem;
  }
</style>
