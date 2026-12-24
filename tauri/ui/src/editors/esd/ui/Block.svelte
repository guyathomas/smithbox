<!-- A state, a command, a transition, or a heading between them, as a block (`EsdStateView.cs`). -->
<script lang="ts">
  import { Icon, t, tooltip } from '$lib/kit'
  import type { EsdBlockRow } from '../../../bindings/ed-esd/ui'
  import Chip from './Chip.svelte'
  import { blockColor, FLOWS, SECTIONS, wordOf } from './format'

  interface Props {
    row: EsdBlockRow
    selected: boolean
    /** The structured view, where states can be inside transitions. */
    code: boolean
  }

  let { row, selected, code }: Props = $props()

  const flow = $derived(
    row.kind === 'Condition' ? (row.isMissing ? 'Missing' : (row.branch?.flow ?? 'None')) : undefined,
  )
</script>

{#snippet mark(key: string)}<span class="mark" {@attach tooltip(t(`${key}_TT`))}>{t(`${key}_Chip`)}</span>{/snippet}

<div
  class={['block', row.kind, { selected, inline: row.kind === 'State' && row.step?.inline, problem: row.hasProblem }]}
  style:--color={blockColor(row)}
  {@attach tooltip(row.kind === 'ConditionEnd' || !row.tip ? undefined : { text: row.tip, wide: true })}
>
  {#if row.kind === 'Function'}
    <span class="title">{t('ESD_Code_Function', row.title)}</span>
    {#each { length: row.args }, at (at)}<span class="slot">arg{at}</span>{:else}
      <span class="dim">{t('ESD_Code_No_Args')}</span>
    {/each}
  {:else if row.kind === 'State'}
    <span class="title">{t('ESD_States_State_Title', row.state ?? '')}</span>
    {#if row.name}<span class="alias">{row.name}</span>{/if}
    {#if row.isStart}<span class="mark">{t('ESD_States_Start_Chip')}</span>{/if}
    {#if row.isUnreached}<span class="mark warn">{t('ESD_States_Unreached_Chip')}</span>{/if}
    {#if row.step?.loopHead}{@render mark('ESD_Code_Loop')}{/if}
    {#if row.step?.waits}{@render mark('ESD_Code_Waits')}{/if}
    {#if row.step?.stops}{@render mark('ESD_Code_Stops')}{/if}
  {:else if row.kind === 'Section'}
    <span>{t(SECTIONS[row.list])}</span>
  {:else if row.kind === 'Command'}
    <span class={['title', row.style === 'Unknown' && 'dim']}>{row.name}</span>
    {#if row.isMissing}<span class="mark warn">{t('ESD_States_Missing_Chip')}</span>{/if}
    {#each row.args as chip, at (at)}<Chip {chip} arg={at} />{/each}
  {:else if row.kind === 'Condition'}
    <span class="title">{wordOf(row)}</span>
    {#if row.test}<Chip chip={row.test} arg={null} />{/if}
    {#if row.target !== null && flow}
      {const { color, icon, key } = $derived(FLOWS[flow])}
      {#if !row.branch}<span class="dim">{t('ESD_States_Goes_To')}</span>{/if}
      <span class="target" style:background={color} data-target>
        {#if icon}<Icon name={icon} />{/if}
        {key ? t(key, row.target, '').trim() : ''}
      </span>
    {:else if row.hasSubconditions && !code}
      <span class="dim">{t('ESD_States_Then')}</span>
    {/if}
    {#if row.shared > 1}<span class="shared">{t('ESD_States_Shared_Chip', row.shared)}</span>{/if}
    {#if row.isCut}<span class="dim">…</span>{/if}
  {/if}
</div>

<style>
  .block {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    box-sizing: border-box;
    width: max-content;
    height: 100%;
    padding: 0 0.6rem;
    border-radius: 4px;
    background: var(--color);
    color: white;
    white-space: nowrap;
  }

  .block:hover {
    background: color-mix(in srgb, var(--color), white 12%);
  }

  .Function,
  .State {
    min-width: 14rem;
    border-radius: 10px 10px 0 0;
  }

  .State.inline {
    min-width: 0;
    border-radius: 1rem;
  }

  .Section {
    border-radius: 0 3px 3px 0;
    color: rgb(255 255 255 / 75%);
  }

  .ConditionEnd {
    width: 8rem;
    border-radius: 0 0 4px 4px;
  }

  .problem {
    outline: 1.5px solid var(--ImGui_Invalid_Text_Color, #f24d4d);
    outline-offset: -1.5px;
  }

  .selected {
    box-shadow: inset 0 0 0 2px white;
  }

  .block > * {
    flex: none;
  }

  .alias {
    color: var(--ImGui_AliasName_Text);
  }

  .dim {
    color: rgb(255 255 255 / 65%);
  }

  .mark,
  .slot,
  .shared,
  .target {
    padding: 0 0.45rem;
    border-radius: 1rem;
    background: #d9d9e6;
    color: #1a1a1a;
    line-height: 1.25rem;
  }

  .warn {
    background: #f2a659;
  }

  .slot {
    background: #f2bf40;
  }

  .shared {
    background: #ccb3f2;
  }

  .target {
    cursor: pointer;
  }
</style>
