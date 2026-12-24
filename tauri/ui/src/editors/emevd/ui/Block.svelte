<!-- One instruction as a block (`EmevdBlockView.DrawBlock`). What a click does is up to the list: this only marks its parts. -->
<script lang="ts">
  import { Icon, t, tooltip } from '$lib/kit'
  import type { EmevdViewArg, EmevdViewLine, EmevdViewRow } from '../../../bindings/ed-emevd/ui'
  import { blockColor } from './format'

  interface Props {
    line: EmevdViewLine
    row: EmevdViewRow
    names: boolean
    selected: boolean
    /** The properties are of this one. */
    active: boolean
  }

  let { line, row, names, selected, active }: Props = $props()

  /** An else part or a case has the line of its jump, and shows no arguments. */
  const part = $derived(
    row.kind === 'Else' ? t('EMEVD_Script_Else') : row.kind === 'Case' ? t('EMEVD_Script_Case') : undefined,
  )
  const called = $derived(line.starts?.event != null ? line.starts : undefined)
  const about = $derived.by(() => {
    const { key, name, call, starts } = line
    if (call) return t('EMEVD_Script_Inline_TT', key, name, starts?.label ?? '', call.key, call.name)
    const what =
      line.class === null
        ? t('EMEVD_Script_Block_No_Layout_TT', key)
        : t('EMEVD_Script_Block_TT', key, name, line.class, line.confidence ?? '')
    return starts ? `${what}\n${t('EMEVD_Script_Block_Call_TT')}` : what
  })
  const aboutArg = ({ name, offset, refers }: EmevdViewArg) =>
    [
      refers,
      offset === null
        ? t('EMEVD_Script_Inline_Fixed_TT', name, line.starts?.label ?? '')
        : t('EMEVD_Script_Chip_TT', name),
    ]
      .filter(Boolean)
      .join('\n')
</script>

<div
  class={[
    'block',
    line.kind === 'End' && !line.isCap ? 'Command' : line.kind,
    { selected, active, via: line.call !== null },
  ]}
  style:--color={blockColor(line)}
>
  {#if row.endRow !== null || row.hidden !== null}
    <span class="caret" data-toggle><Icon name={row.hidden === null ? 'CaretDown' : 'CaretRight'} /></span>
  {/if}
  <span class={['name', !line.hasName && !part && 'dim']} {@attach tooltip(about)}>{part ?? line.name}</span>
  {#if row.isSwitch}<span class="note">{t('EMEVD_Script_Switch')}</span>{/if}
  {#if line.exits !== null}<span class="note">{t('EMEVD_Script_Exit', line.exits)}</span>{/if}
  {#if row.hidden !== null}<span class="note">{t('EMEVD_Script_Collapsed', row.hidden)}</span>{/if}
  {#if part}
    <span class="dim">{row.kind === 'Case' ? line.name : line.key}</span>
  {:else if line.args}
    {#each line.args as arg, at (at)}
      {#if names}<span class="dim">{arg.name}</span>{/if}
      <span
        class={['chip', arg.slot && 'slot', arg.offset === null && 'fixed']}
        data-offset={arg.offset}
        data-sets={line.call ? arg.name : undefined}
        {@attach tooltip(aboutArg(arg))}
      >
        {arg.text}
      </span>
    {/each}
    {#if line.call}
      <span class="dim">{t('EMEVD_Script_Inline_Via', line.starts?.label ?? '')}</span>
    {:else if called}
      <span class="dim">
        <Icon name="LongArrowRight" />
        {called.file === null ? called.label : `${called.file}: ${called.label}`}
      </span>
    {:else if line.starts}
      <span class="missing">{t('EMEVD_Script_Call_Missing')}</span>
    {/if}
  {:else}
    <span class="dim">{line.hasName ? `${line.key} ${line.raw}` : line.raw}</span>
  {/if}
  {#if line.layer !== null}
    <span class="note layer">{t('EMEVD_Script_Layer', line.layer.toString(16).toUpperCase())}</span>
  {/if}
</div>

<style>
  .block {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    height: 100%;
    padding: 0 0.5rem;
    overflow: hidden;
    border-radius: 4px;
    background: var(--color);
    color: white;
    white-space: nowrap;
  }

  .block:hover {
    background: color-mix(in srgb, var(--color), white 12%);
  }

  .block > * {
    flex: none;
  }

  .Condition {
    padding: 0 1.1rem;
    clip-path: polygon(0.8rem 0, calc(100% - 0.8rem) 0, 100% 50%, calc(100% - 0.8rem) 100%, 0.8rem 100%, 0 50%);
  }

  .End {
    border-radius: 0 0 8px 8px;
  }

  .Label {
    border-left: 6px solid #8cbff2;
    border-radius: 0 3px 3px 0;
  }

  .via {
    border-left: 4px solid #9e428c;
  }

  .selected {
    box-shadow: inset 0 0 0 1.5px rgb(255 255 255 / 60%);
  }

  .active {
    box-shadow: inset 0 0 0 2px white;
  }

  .caret {
    width: 0.9rem;
    cursor: pointer;
    text-align: center;
  }

  .dim {
    color: rgb(255 255 255 / 65%);
  }

  .missing {
    color: var(--ImGui_Warning_Text_Color);
  }

  .chip,
  .note {
    padding: 0 0.4rem;
    border-radius: 1rem;
    background: color-mix(in srgb, var(--color), black 40%);
  }

  .note {
    background: color-mix(in srgb, var(--color), black 50%);
  }

  .chip[data-offset] {
    cursor: pointer;
  }

  .chip[data-offset]:hover {
    background: color-mix(in srgb, var(--color), black 55%);
  }

  .fixed {
    background: color-mix(in srgb, var(--color), black 20%);
  }

  .slot,
  .slot[data-offset]:hover {
    background: #f2bf40;
    color: black;
  }

  .layer {
    margin-left: auto;
  }
</style>
