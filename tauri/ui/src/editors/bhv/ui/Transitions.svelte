<!-- Where the state leads to and on what conditions, and what leads to it (`BhvTransitionView.cs`). -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import { EmptyState, ErrorPanel, IconButton, t, tooltip, Tree, VirtualList, type MenuItem } from '$lib/kit'
  import Header from './Header.svelte'
  import { addTransition, conditionItems, onOff, transitionItems } from './menus'
  import { run, useBhv, useSettings } from './shared.svelte'

  const bhv = useBhv()
  const { api, answer } = bhv
  const settings = useSettings()
  const info = $derived(answer.value)
  const shown = $derived(info?.state)
  const isInState = $derived(info?.target?.place.kind === 'Transition' || info?.target?.place.kind === 'Condition')
  const active = $derived(isInState ? info?.target?.object : undefined)
  let incoming = $state<number>()

  const add = () => shown && bhv.edit({ kind: 'AddTransition', state: shown.object, target: null })
  const gameOrder = () => onOff(settings, 'BehaviorEditor_Transitions_Game_Order', 'BHV_View_Toggle_Game_Order')

  function menu(row: ListRow | undefined): MenuItem[] {
    if (!row?.cells.length) return [addTransition(bhv, shown?.object)]
    const [, , kind, index, count, transition] = row.cells
    const entry = { object: row.id, index: Number(index), count: Number(count) }
    return kind === 'condition'
      ? conditionItems(bhv, Number(transition), entry)
      : transitionItems(bhv, shown?.object, entry)
  }
  const follow = (row: ListRow) => row.cells[2] === 'transition' && run(api.call('bhv/follow', row.id))
</script>

{#snippet outgoing(row: ListRow)}
  {const [text = '', tip = ''] = $derived(row.cells)}
  <span class="kit-cut text" {@attach tooltip({ text: [text, tip].filter(Boolean).join('\n\n'), wide: true })}>
    {text}
  </span>
{/snippet}
{#snippet from(row: ListRow)}
  <span class="kit-cut text" {@attach tooltip(t('BHV_TransitionView_Jump_TT'))}>{row.cells[0]}</span>
{/snippet}

{#if answer.error && !info}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if info && (!info.file || !shown)}
  <EmptyState title={t(info.file ? 'BHV_Label_Select_State' : 'BHV_Label_Select_File')} />
{:else if info?.file && shown}
  <div class="panel">
    <Header title={t('BHV_Window_Transitions')} cog={() => [addTransition(bhv, shown.object), '-', gameOrder()]}>
      <IconButton
        icon="Plus"
        label={t('BHV_Edit_Add_Transition')}
        tip={t('BHV_Edit_Add_Transition_TT')}
        onclick={add}
      />
      <IconButton
        icon="SortAmountDesc"
        label={t('BHV_View_Toggle_Game_Order')}
        tip={t('BHV_View_Toggle_Game_Order_TT')}
        pressed={settings.values.BehaviorEditor_Transitions_Game_Order ?? false}
        onclick={() =>
          settings.set({
            BehaviorEditor_Transitions_Game_Order: !settings.values.BehaviorEditor_Transitions_Game_Order,
          })}
      />
      <span class="state kit-cut">{info.stateLabel}</span>
    </Header>
    <h3 {@attach tooltip({ text: t('BHV_TransitionView_Outgoing_TT'), wide: true })}>
      {t('BHV_TransitionView_Outgoing', info.leaving)}
    </h3>
    <div class="outgoing">
      <Tree
        source="bhv/transitions"
        args={{ state: shown.object }}
        label={t('BHV_TransitionView_Outgoing', info.leaving)}
        row={outgoing}
        multiple={false}
        {active}
        outdated={bhv.outdated}
        onactivate={follow}
        ontoggle={(row, open) => run(api.call('bhv/open', { row: row.id, open }))}
        {menu}
      >
        {#snippet empty()}<EmptyState title={t('BHV_TransitionView_No_Outgoing')} />{/snippet}
      </Tree>
    </div>
    <h3 {@attach tooltip({ text: t('BHV_TransitionView_Incoming_TT'), wide: true })}>
      {t('BHV_TransitionView_Incoming', incoming ?? 0)}
    </h3>
    <div class="incoming">
      <VirtualList
        source="bhv/incoming"
        args={{ state: shown.object }}
        label={t('BHV_TransitionView_Incoming', incoming ?? 0)}
        row={from}
        multiple={false}
        bind:count={incoming}
        outdated={bhv.outdated}
      >
        {#snippet empty()}<EmptyState title={t('BHV_StateList_No_Incoming_TT')} />{/snippet}
      </VirtualList>
    </div>
  </div>
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .state {
    align-self: center;
    min-width: 0;
  }

  h3 {
    flex: none;
    margin: 0;
    padding: 0.2rem 0.4rem;
    border-block: 1px solid var(--kit-line);
    color: var(--kit-muted);
    font: inherit;
  }

  .outgoing,
  .incoming {
    display: flex;
    flex: 2 1 0;
    flex-direction: column;
    min-height: 4rem;
  }

  .incoming {
    flex: 1 1 0;
  }

  /* Two spaces are between its parts */
  .text {
    white-space: pre;
  }
</style>
