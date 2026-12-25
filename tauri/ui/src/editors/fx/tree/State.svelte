<!-- A state: what makes the effect leave it, and in the older games what it does. -->
<script lang="ts">
  import { type DocId } from '$lib/api'
  import { Button, IconButton, Section, Select, t, tooltip } from '$lib/kit'
  import type { ExitEdit, FxTreeEdit } from '../../../bindings/ed-fx/edits'
  import type { FxExit, InspectedFxState } from '../../../bindings/ed-fx/ui_tree'
  import { run, type Effects } from '../ui/shared.svelte'
  import Expression from './Expression.svelte'
  import Operand from './Operand.svelte'

  let { effects, doc, state: shown }: { effects: Effects; doc: DocId; state: InspectedFxState } = $props()
  const { api, view } = $derived(effects)

  const change = (exit: FxExit) => (edit: ExitEdit) =>
    api.call('fx/exit/set', { view: view.view, doc, exit: exit.item, edit, isLive: false })
  const editTree = (edit: FxTreeEdit) => run(api.call('fx/tree/edit', { view: view.view, doc, edit }))
  const select = (item: number) => run(api.call('fx/view/select-item', { view: view.view, item }))

  const targetName = (state: number) => (state < 0 ? t('FX_Condition_End') : t('FX_Condition_State', state))
  const targets = (exit: FxExit) => {
    const known = Array.from({ length: shown.states }, (_, state) => state)
    const all = [...(shown.isNewer ? [-1] : []), ...known]
    if (!all.includes(exit.target)) all.push(exit.target)
    return all.map((state) => ({ value: String(state), label: targetName(state) }))
  }
</script>

{#snippet target(exit: FxExit, label: string, tip: string)}
  <Select
    value={String(exit.target)}
    options={targets(exit)}
    {label}
    tip={t(tip)}
    onselect={(state) => change(exit)({ kind: 'target', state: Number(state) })}
  />
  {#if exit.target >= shown.states}<p class="warning">{t('FX_Inspector_Condition_Target_Missing')}</p>{/if}
{/snippet}

{#if shown.isNewer}
  <Section title={t('FX_Inspector_State_Header', shown.index)} tip={t('FX_Inspector_State_Header_TT')}>
    <p>
      {shown.index === 0 ? t('FX_Inspector_State_Start') : t('FX_Inspector_State_Config_Changes', shown.changed)}
    </p>
  </Section>
  <Section title={t('FX_Inspector_Conditions_Header')} tip={t('FX_Inspector_Conditions_Header_TT')}>
    {#each shown.exits as exit, index (exit.item)}
      {const [left, right] = $derived(exit.condition.parts)}
      {const move = (step: number) => editTree({ kind: 'move', item: exit.item, step })}
      <section class={['exit', { selected: exit.item === shown.exit }]} aria-label={exit.name}>
        <div class="heading">
          <span class="name">{t('FX_Inspector_Condition', index + 1, exit.name)}</span>
          <IconButton
            plain
            icon="ArrowUp"
            label={t('FX_EffectTree_Move_Up')}
            disabled={index === 0}
            onclick={() => move(-1)}
          />
          <IconButton
            plain
            icon="ArrowDown"
            label={t('FX_EffectTree_Move_Down')}
            disabled={index === shown.exits.length - 1}
            onclick={() => move(1)}
          />
          <IconButton
            plain
            icon="Minus"
            label={t('FX_Inspector_Condition_Remove_TT')}
            onclick={() => editTree({ kind: 'delete', item: exit.item })}
          />
        </div>
        <div class="rows">
          {#if left}
            <span>{t('FX_Inspector_Condition_Left')}</span>
            <Operand part={left} path={0} label={t('FX_Inspector_Condition_Left')} onset={change(exit)} />
          {/if}
          <span>{t('FX_Inspector_Condition_Operator')}</span>
          <Select
            value={exit.condition.operator ?? ''}
            options={exit.condition.operators.map((value) => ({ value, label: value }))}
            label={t('FX_Inspector_Condition_Operator')}
            onselect={(operator) => change(exit)({ kind: 'operator', part: [], operator })}
          />
          {#if right}
            <span>{t('FX_Inspector_Condition_Right')}</span>
            <Operand part={right} path={1} label={t('FX_Inspector_Condition_Right')} onset={change(exit)} />
          {/if}
          <span>{t('FX_Inspector_Condition_Target')}</span>
          <div>{@render target(exit, t('FX_Inspector_Condition_Target'), 'FX_Inspector_Condition_Target_TT')}</div>
        </div>
      </section>
    {:else}
      <p>{t('FX_Inspector_No_Conditions')}</p>
    {/each}
    <div>
      <Button
        icon="Plus"
        tip={t('FX_Inspector_Condition_Add_TT')}
        onclick={() => editTree({ kind: 'addExit', state: shown.item })}
      >
        {t('FX_Inspector_Condition_Add')}
      </Button>
    </div>
  </Section>
{:else}
  <Section title={t('FX_Inspector_State_Header', shown.index)} tip={t('FX_Inspector_Ffx_State_TT')}>
    {#each shown.exits as exit, index (exit.item)}
      <section class={['exit', { selected: exit.item === shown.exit }]} aria-label={exit.name}>
        <span class="name">{t('FX_Inspector_Exit', index + 1, exit.name)}</span>
        {#if exit.isEditable}
          <div class="rows">
            <span>{t('FX_Inspector_Exit_Target')}</span>
            <div>{@render target(exit, t('FX_Inspector_Exit_Target'), 'FX_Inspector_Exit_Target_TT')}</div>
          </div>
          <Expression part={exit.condition} path={[]} onset={change(exit)} />
        {/if}
      </section>
    {:else}
      <p>{t('FX_Inspector_State_No_Exits')}</p>
    {/each}
    <p>{t('FX_Inspector_State_Actions', shown.actions.length)}</p>
    {#each shown.actions as { item, name } (item)}
      <button type="button" class="link" {@attach tooltip(t('FX_Inspector_Call_TT'))} onclick={() => select(item)}>
        {name}
      </button>
    {/each}
  </Section>
{/if}

<style>
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .exit {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    padding: 0.4rem;
    border: 1px solid var(--kit-line);
    border-radius: 3px;
  }

  .selected {
    border-color: var(--kit-accent);
  }

  .heading {
    display: flex;
    align-items: center;
    gap: 0.15rem;
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .rows {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    align-items: center;
    gap: 0.3rem 0.6rem;
  }

  .rows > span {
    color: var(--kit-muted);
  }

  .link {
    padding: 0.1rem 0.3rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    cursor: pointer;
  }

  .link:hover {
    background: var(--kit-row);
  }

  .warning {
    color: var(--kit-warning);
  }
</style>
