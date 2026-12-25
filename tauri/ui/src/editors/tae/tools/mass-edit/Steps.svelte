<!-- What an edit does, one after the other: to the matches, or to the events that are added. -->
<script lang="ts">
  import { Button, Checkbox, Combo, IconButton, Select, t, TextField, tooltip } from '$lib/kit'
  import type { FormField, Operator, Step } from '../../../../bindings/ed-tae/tae_edit'
  import { addStep, pickField } from './state.svelte'
  import { fieldLabel, operators } from './texts'

  interface Props {
    steps: Step[]
    fields: FormField[]
    /** Of how many matches. Fields that not all of them have say how many do. */
    total?: number
  }

  let { steps, fields, total }: Props = $props()

  const labelOf = (field: FormField) =>
    total !== undefined && field.count < total
      ? `${fieldLabel(field)}  ${t('TAE_MassEditTool_Field_Event_Count', field.count)}`
      : fieldLabel(field)

  function pick(step: Step, name: string) {
    const field = fields.find((field) => field.name === name)
    if (field) pickField(step, field)
  }

  const isFactor = (operator: Operator) => ['Scale', 'MultiplyBy', 'DivideBy'].includes(operator)
  const isTime = ({ kind }: FormField) => kind === 'Time' || kind === 'Times'
  function hintOf({ operator, inFrames }: Step, field: FormField): string {
    if (isFactor(operator)) return t('TAE_MassEditTool_Step_Factor_Hint')
    if (!isTime(field)) return t('TAE_MassEditTool_Step_Value_Hint')
    return t(inFrames ? 'TAE_MassEditTool_Step_Frames_Hint' : 'TAE_MassEditTool_Step_Seconds_Hint')
  }
</script>

{#each steps as step, index (step)}
  {const field = $derived(fields.find(({ name }) => name === step.field))}
  <div class="part">
    <div class="line">
      <Combo
        value={step.field}
        options={fields.map((field) => ({ value: field.name, label: labelOf(field) }))}
        onselect={(name) => pick(step, name)}
        label={t('TAE_MassEditTool_Step_Pick_Field')}
        placeholder={t('TAE_MassEditTool_Step_Pick_Field')}
        tip={t('TAE_MassEditTool_Step_Field_TT')}
      />
      <IconButton
        icon="Minus"
        label={t('TAE_MassEditTool_Step_Remove_TT')}
        onclick={() => void steps.splice(index, 1)}
      />
    </div>
    {#if field}
      {const takesValue = $derived(step.operator !== 'Toggle' && step.operator !== 'ResetToDefault')}
      <div class="line">
        <div class={{ how: takesValue, all: !takesValue }}>
          <Select
            value={step.operator}
            options={field.operators.map((value) => ({ value, label: t(operators[value]) }))}
            onselect={(operator) => void (step.operator = operator as Operator)}
            label={t('TAE_MassEditTool_Action_Header')}
            tip={t(`${operators[step.operator]}_TT`)}
          />
        </div>
        {#if step.operator === 'Set' && field.choices.length}
          <Combo
            value={step.value}
            options={field.choices}
            onselect={(value) => void (step.value = value)}
            label={t('TAE_MassEditTool_Step_Pick_Value')}
            placeholder={t('TAE_MassEditTool_Step_Pick_Value')}
            tip={t('TAE_MassEditTool_Step_Value_TT')}
          />
        {:else if takesValue}
          {const hint = $derived(hintOf(step, field))}
          <TextField
            value={step.value}
            oncommit={(typed) => void (step.value = typed)}
            label={hint}
            placeholder={hint}
            {@attach tooltip(
              field.valueType
                ? t('TAE_MassEditTool_Step_Value_Typed_TT', field.valueType)
                : t('TAE_MassEditTool_Step_Value_TT'),
            )}
          />
          {#if isTime(field) && !isFactor(step.operator)}
            <Checkbox
              checked={step.inFrames}
              onchange={(on) => void (step.inFrames = on)}
              tip={t('TAE_MassEditTool_Step_Frames_TT')}
            >
              {t('TAE_MassEditTool_Step_Frames')}
            </Checkbox>
          {/if}
        {/if}
      </div>
    {/if}
  </div>
{/each}
<div>
  <Button tip={t('TAE_MassEditTool_Step_Add_TT')} onclick={() => addStep(steps)}>
    {t('TAE_MassEditTool_Step_Add')}
  </Button>
</div>

<style>
  .part {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  .part + .part {
    padding-top: 0.3rem;
    border-top: 1px solid var(--kit-line);
  }

  .line {
    display: flex;
    gap: 0.3rem;
    min-width: 0;
  }

  .how,
  .all {
    display: flex;
    flex: 0 0 35%;
    min-width: 0;
  }

  .all {
    flex: 1;
  }
</style>
