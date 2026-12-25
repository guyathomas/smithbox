<!-- The generators and states of a behavior as a tree (`HavokOutlineView.cs`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import type { ListRow } from '$lib/api'
  import { EmptyState, IconButton, t, tooltip, Tree, VanillaMark, type MenuItem } from '$lib/kit'
  import { defineShortcuts, keyText } from '$lib/shell'
  import type { BehaviorViewInfo } from '../../../bindings/ed-havok/behavior_ui'
  import { item, onOff } from '../../hkx/ui/menus'
  import { useSettings } from '../../hkx/ui/shared.svelte'
  import { actionsOf } from './actions.svelte'
  import { copyText, run, type Behavior } from './shared.svelte'
  import Top from './Top.svelte'

  let { behavior, info }: { behavior: Behavior; info: BehaviorViewInfo } = $props()
  const { api, havok, of, options } = untrack(() => behavior)
  const settings = useSettings()
  const title = $derived(t('HAVOK_BehaviorView_Tab_Outline'))
  let list = $state<ReturnType<typeof Tree>>()

  const back = () => run(api.call('behavior/history', { ...of, isForward: false }))
  const forward = () => run(api.call('behavior/history', { ...of, isForward: true }))
  defineShortcuts([
    { id: 'HavokEditor_Navigate_Back', context: 'behavior', run: back },
    { id: 'HavokEditor_Navigate_Forward', context: 'behavior', run: forward },
  ])
  const modifiers = $derived(!!settings.values.BehaviorEditor_Outline_Show_Modifiers)
  const cog = (): MenuItem[] => [
    item('HAVOK_Cog_Back', back, {
      tip: t('HAVOK_OutlineView_Back_TT'),
      disabled: !info.canGoBack,
      shortcut: 'HavokEditor_Navigate_Back',
    }),
    item('HAVOK_Cog_Forward', forward, {
      tip: t('HAVOK_OutlineView_Forward_TT'),
      disabled: !info.canGoForward,
      shortcut: 'HavokEditor_Navigate_Forward',
    }),
    '-',
    onOff(settings, 'BehaviorEditor_Outline_Show_Modifiers', 'HAVOK_OutlineView_Show_Modifiers'),
  ]
  const actions = actionsOf(untrack(() => behavior))
  const menu = (row: ListRow | undefined): MenuItem[] =>
    row?.cells.length
      ? actions.node(row, [item('HAVOK_FileView_ContextAction_CopyName', () => copyText(row.cells[0] ?? ''))])
      : []
</script>

{#snippet node({ cells, vanilla }: ListRow)}
  {const [label = '', tag, shared, cycle, , off] = $derived(cells)}
  {#if cycle}
    <span class="cycle kit-cut">{label}</span>
  {:else}
    <span class={['name', off && 'muted']}><VanillaMark status={vanilla}>{label}</VanillaMark></span>
    <span class="muted">{tag}</span>
    {#if off}<span class="muted">{t('HAVOK_Modifiers_Disabled_Tag')}</span>{/if}
    {#if shared}
      <span class="shared" {@attach tooltip({ text: t('HAVOK_OutlineView_Shared_TT', shared), wide: true })}>
        {t('HAVOK_OutlineView_Shared', shared)}
      </span>
    {/if}
  {/if}
{/snippet}

<div class="panel">
  <Top {behavior} {info} {title} {cog} onleave={() => list?.focus()}>
    <IconButton
      icon="ArrowLeft"
      label={t('HAVOK_Cog_Back')}
      tip={`${t('HAVOK_OutlineView_Back_TT')} (${keyText('HavokEditor_Navigate_Back')})`}
      disabled={!info.canGoBack}
      onclick={back}
    />
    <IconButton
      icon="ArrowRight"
      label={t('HAVOK_Cog_Forward')}
      tip={`${t('HAVOK_OutlineView_Forward_TT')} (${keyText('HavokEditor_Navigate_Forward')})`}
      disabled={!info.canGoForward}
      onclick={forward}
    />
    <IconButton
      icon="Sliders"
      label={t('HAVOK_OutlineView_Show_Modifiers')}
      tip={t('HAVOK_OutlineView_Show_Modifiers_TT')}
      pressed={modifiers}
      onclick={() => settings.set({ BehaviorEditor_Outline_Show_Modifiers: !modifiers })}
    />
  </Top>
  <Tree
    bind:this={list}
    source="behavior/outline"
    args={{ ...of, ...options.search }}
    label={title}
    row={node}
    multiple={false}
    {...info.active === null ? {} : { active: info.active }}
    outdated={havok.outdated}
    ontoggle={(row, open) => run(api.call('behavior/outline/open', { ...of, row: row.id, open }))}
    {menu}
  >
    {#snippet empty()}<EmptyState title={t('HAVOK_UI_No_Match')} />{/snippet}
  </Tree>
</div>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .name {
    white-space: nowrap;
  }

  .muted {
    color: var(--kit-muted);
    white-space: nowrap;
  }

  .shared {
    color: var(--ImGui_AliasName_Text);
    white-space: nowrap;
  }

  .cycle {
    color: var(--kit-error);
  }
</style>
