<!-- One rule of the Modified Filter. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Checkbox, IconButton, t, TextField, tooltip } from '$lib/kit'
  import type { FilterChange, FilterRule } from '../../../bindings/ed-param/finders_compare'
  import Autofill from '../ui_mass_edit/Autofill.svelte'

  interface Props {
    rule: FilterRule
    /** Its place, from 1. */
    number: number
    isLast: boolean
    /** Whether it is used now. */
    isActive: boolean
    /** Fails when it couldn't be done. */
    change: (change: FilterChange) => Promise<void>
  }

  let { rule, number, isLast, isActive, change }: Props = $props()
  const api = useProject()

  const run = (what: FilterChange) => void change(what).catch(() => {})
</script>

<div class="rule" role="group" aria-label={t('PARAM_ModifiedFilter_Rule_Title', number)}>
  <div class="top">
    <Checkbox
      checked={rule.enabled}
      target={rule.id}
      onchange={(enabled, rule) => change({ kind: 'Edit', rule, enabled }).catch(() => {})}
      tip={t('PARAM_ModifiedFilter_Rule_Enabled_TT')}
    >
      {t('PARAM_ModifiedFilter_Rule_Title', number)}
    </Checkbox>
    <span class="count">{isActive ? t('PARAM_ModifiedFilter_Rule_Count', rule.count) : ''}</span>
    <IconButton
      plain
      icon="ArrowUp"
      label={t('PARAM_ModifiedFilter_Rule_Move_Up_TT')}
      disabled={number === 1}
      onclick={() => run({ kind: 'Move', rule: rule.id, up: true })}
    />
    <IconButton
      plain
      icon="ArrowDown"
      label={t('PARAM_ModifiedFilter_Rule_Move_Down_TT')}
      disabled={isLast}
      onclick={() => run({ kind: 'Move', rule: rule.id, up: false })}
    />
    <IconButton
      plain
      icon="Times"
      label={t('PARAM_ModifiedFilter_Rule_Remove_TT')}
      onclick={() => run({ kind: 'Remove', rule: rule.id })}
    />
  </div>
  <span class="kit-cut" {@attach tooltip(t('PARAM_ModifiedFilter_Param_TT'))}>
    {t('PARAM_ModifiedFilter_Param_Selector')}
  </span>
  <Autofill {api} part="Params" onfill={(params) => run({ kind: 'Edit', rule: rule.id, params })} />
  <TextField
    value={rule.params}
    target={rule.id}
    oncommit={(params, rule) => change({ kind: 'Edit', rule, params })}
    label={t('PARAM_ModifiedFilter_Param_Selector')}
    placeholder={t('PARAM_ModifiedFilter_Param_Selector_Hint')}
  />
  <span class="kit-cut" {@attach tooltip(t('PARAM_ModifiedFilter_Row_Selector_TT'))}>
    {t('PARAM_ModifiedFilter_Row_Selector')}
  </span>
  <Autofill
    {api}
    part="Rows"
    excludeFilter="modifiedfilter"
    onfill={(rows) => run({ kind: 'Edit', rule: rule.id, rows })}
  />
  <TextField
    value={rule.rows}
    target={rule.id}
    oncommit={(rows, rule) => change({ kind: 'Edit', rule, rows })}
    label={t('PARAM_ModifiedFilter_Row_Selector')}
    placeholder={t('PARAM_ModifiedFilter_Row_Selector_Hint')}
  />
  {#if rule.error}
    <!-- With matches elsewhere it may only be that not every param has the field -->
    <p class={['error', rule.count > 0 && 'partly']} role={rule.count > 0 ? undefined : 'alert'}>
      {t('PARAM_ModifiedFilter_Rule_Failed', rule.failed, rule.error)}
    </p>
  {/if}
</div>

<style>
  .rule {
    display: grid;
    grid-template-columns: fit-content(36%) auto minmax(0, 1fr);
    align-items: center;
    gap: 0.2rem 0.5rem;
    padding: 0.3rem;
    border: 1px solid var(--kit-line);
  }

  .top,
  .error {
    grid-column: 1 / -1;
  }

  .top {
    display: flex;
    align-items: center;
    gap: 0.2rem;
  }

  .count {
    flex: 1;
    margin-inline: 0.4rem;
    color: var(--kit-muted);
    text-align: end;
  }

  .error {
    color: var(--kit-error);
  }

  .partly {
    color: var(--kit-muted);
  }
</style>
