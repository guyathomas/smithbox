<!-- One rule of an infusion: what becomes of a field. The cog shows where its value comes from. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, Checkbox, Combo, IconButton, Select, t, TextField, tooltip } from '$lib/kit'
  import type { GeneratorRule, RuleChange, RuleOp } from '../../../bindings/ed-param/weapon_generator'
  import { keptOf } from './state.svelte'

  let { rule, param }: { rule: GeneratorRule; param: string } = $props()

  const api = useProject()
  const kept = keptOf(api)
  const isOpen = $derived(kept.opened.has(rule.id))

  const run = (change: Parameters<typeof kept.change>[0]) => void kept.change(change).catch(() => {})
  const edit = (change: RuleChange) => kept.change({ kind: 'Rule', ...change })

  const ops: { value: RuleOp; label: string }[] = $derived([
    { value: 'Set', label: t('PARAM_WeaponGenerator_Op_Set') },
    { value: 'Add', label: t('PARAM_WeaponGenerator_Op_Add') },
    { value: 'Multiply', label: t('PARAM_WeaponGenerator_Op_Multiply') },
    { value: 'ScaleFrom', label: t('PARAM_WeaponGenerator_Op_Scale_From') },
  ])
  const fields = () => api.call('param/weapon-generator/fields', { param })
  const orNone = async () => [{ value: '', label: t('PARAM_WeaponGenerator_Field_None') }, ...(await fields())]

  const missing = (field: string) =>
    rule.unknown.includes(field) ? t('PARAM_WeaponGenerator_Rule_Field_Unknown_TT', field) : undefined
  const missingSources = $derived(
    rule.op === 'ScaleFrom'
      ? rule.sources
          .split('+')
          .map((field) => missing(field.trim()))
          .filter(Boolean)
          .join(' ')
      : '',
  )

  /** What the closed details hold. */
  const summary = $derived(
    [
      rule.op === 'ScaleFrom' && t('PARAM_WeaponGenerator_Summary_From', rule.sources),
      rule.groupField && t('PARAM_WeaponGenerator_Summary_Group', rule.groupField, rule.groups.length),
      rule.round && t('PARAM_WeaponGenerator_Summary_Round'),
      rule.fit !== null && t('PARAM_WeaponGenerator_Summary_Fit', rule.fit),
    ]
      .filter(Boolean)
      .join(' · '),
  )
</script>

<div class="rule" role="group" aria-label={rule.field || t('PARAM_WeaponGenerator_Rule_Field_None')}>
  <Checkbox
    checked={rule.enabled}
    target={rule.id}
    onchange={(enabled, rule) => edit({ rule, enabled })}
    label={t('PARAM_WeaponGenerator_Rule_Enabled_TT')}
    tip={t('PARAM_WeaponGenerator_Rule_Enabled_TT')}
  />
  <div class="field">
    <Combo
      value={rule.field}
      text={rule.field || t('PARAM_WeaponGenerator_Rule_Field_None')}
      options={fields}
      target={rule.id}
      onselect={(field, rule) => edit({ rule, field })}
      label={t('PARAM_WeaponGenerator_Rule_Field')}
      placeholder={t('PARAM_WeaponGenerator_Filter_Hint')}
      tip={t('PARAM_WeaponGenerator_Rule_Field_TT')}
      error={missing(rule.field)}
    />
  </div>
  <div class="value">
    <Select
      value={rule.op}
      options={ops}
      target={rule.id}
      onselect={(op, rule) => edit({ rule, op: op as RuleOp })}
      label={t('PARAM_WeaponGenerator_Rule_Op')}
      tip={t('PARAM_WeaponGenerator_Rule_Op_TT')}
    />
    <span
      class="text"
      {@attach tooltip(
        t(
          rule.groupField.trim()
            ? 'PARAM_WeaponGenerator_Rule_Value_Grouped_TT'
            : 'PARAM_WeaponGenerator_Rule_Value_TT',
        ),
      )}
    >
      <TextField
        value={rule.value}
        target={rule.id}
        oncommit={(value, rule) => edit({ rule, value })}
        label={t('PARAM_WeaponGenerator_Rule_Value')}
      />
    </span>
    <IconButton
      plain
      icon="Cog"
      pressed={isOpen}
      label={t('PARAM_WeaponGenerator_Rule_Details_TT')}
      onclick={() => kept.toggle(rule.id)}
    />
    <IconButton
      plain
      icon="Trash"
      label={t('PARAM_WeaponGenerator_Rule_Remove_TT')}
      onclick={() => run({ kind: 'RemoveRule', rule: rule.id })}
    />
  </div>
  {#if summary}
    <p class="summary" {@attach tooltip(rule.fit === null ? undefined : t('PARAM_WeaponGenerator_Summary_Fit_TT'))}>
      {summary}
    </p>
  {/if}
  {#if isOpen}
    <div class="details">
      <Checkbox
        checked={rule.round}
        target={rule.id}
        onchange={(round, rule) => edit({ rule, round })}
        tip={t('PARAM_WeaponGenerator_Rule_Round_TT')}
      >
        {t('PARAM_WeaponGenerator_Rule_Round')}
      </Checkbox>
      {#if rule.op === 'ScaleFrom'}
        <span {@attach tooltip(t('PARAM_WeaponGenerator_Rule_Sources_TT'))}>
          {t('PARAM_WeaponGenerator_Rule_Sources')}
        </span>
        <TextField
          value={rule.sources}
          target={rule.id}
          oncommit={(sources, rule) => edit({ rule, sources })}
          label={t('PARAM_WeaponGenerator_Rule_Sources')}
          error={missingSources || undefined}
        />
      {/if}
      <span {@attach tooltip(t('PARAM_WeaponGenerator_Rule_Group_TT'))}>{t('PARAM_WeaponGenerator_Rule_Group')}</span>
      <Combo
        value={rule.groupField}
        text={rule.groupField || t('PARAM_WeaponGenerator_Field_None')}
        options={orNone}
        target={rule.id}
        onselect={(groupField, rule) => edit({ rule, groupField })}
        label={t('PARAM_WeaponGenerator_Rule_Group')}
        placeholder={t('PARAM_WeaponGenerator_Filter_Hint')}
        tip={t('PARAM_WeaponGenerator_Rule_Group_TT')}
        error={missing(rule.groupField)}
      />
      {#if rule.groupField}
        {#each rule.groups as group (group.id)}
          <div class="group">
            <span class="text" {@attach tooltip(t('PARAM_WeaponGenerator_Group_Key_TT', rule.groupField))}>
              <TextField
                value={group.key}
                target={group.id}
                oncommit={(key, group) => kept.change({ kind: 'Group', group, key })}
                label={t('PARAM_WeaponGenerator_Group_Key_TT', rule.groupField)}
              />
            </span>
            <span class="text" {@attach tooltip(t('PARAM_WeaponGenerator_Group_Value_TT'))}>
              <TextField
                value={group.value}
                target={group.id}
                oncommit={(value, group) => kept.change({ kind: 'Group', group, value })}
                label={t('PARAM_WeaponGenerator_Group_Value_TT')}
              />
            </span>
            <IconButton
              plain
              icon="Trash"
              label={t('PARAM_WeaponGenerator_Group_Remove_TT')}
              onclick={() => run({ kind: 'RemoveGroup', group: group.id })}
            />
          </div>
        {/each}
        <Button onclick={() => run({ kind: 'AddGroup', rule: rule.id })} tip={t('PARAM_WeaponGenerator_Add_Group_TT')}>
          {t('PARAM_WeaponGenerator_Add_Group')}
        </Button>
      {/if}
    </div>
  {/if}
</div>

<style>
  /* The tools are narrow, so the field has a line of its own */
  .rule {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    align-items: center;
    gap: 0.2rem 0.4rem;
    padding-block: 0.2rem;
    border-top: 1px solid var(--kit-line);
  }

  .value,
  .summary,
  .details {
    grid-column: 2;
  }

  .value,
  .group {
    display: flex;
    align-items: center;
    gap: 0.2rem;
  }

  .value > :global(:first-child) {
    flex: 0 1 8rem;
  }

  .text {
    display: flex;
    flex: 1;
    min-width: 0;
  }

  .summary {
    margin: 0;
    color: var(--kit-muted);
    overflow-wrap: anywhere;
  }

  .details {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }
</style>
