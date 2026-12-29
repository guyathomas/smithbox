<!-- The time acts of the source that this view shows. -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import {
    afterSelecting,
    Alias,
    aliasMode,
    EmptyState,
    ErrorPanel,
    IconButton,
    t,
    tooltip,
    VanillaMark,
    VirtualList,
  } from '$lib/kit'
  import { navigate, settingsOf } from '$lib/shell'
  import { exportTimeAct, importTimeAct } from './files'
  import Header from './Header.svelte'
  import { settingKeys, timeActCog, timeActMenu, type TimeActActions } from './menus'
  import NameDialog from './NameDialog.svelte'
  import { run, useTimeActs } from './shared.svelte'

  const timeActs = useTimeActs()
  const { api, view, answer } = timeActs
  const panel = $derived(answer.value)
  const settings = settingsOf(settingKeys)
  let filter = $state.raw({ text: '', exact: false })
  let list = $state<ReturnType<typeof VirtualList>>()

  const active = $derived(panel?.timeAct ?? undefined)
  const jump = $derived(active === undefined ? undefined : () => run(list!.reveal(active)))
  const markers = $derived(settings.values.TimeActEditor_Display_Vanilla_Markers ?? true)

  let renamed = $state.raw<{ timeAct: number; name: string }>()

  /** With the one that is selected once a click has arrived. */
  const onShown = (act: (timeAct: number, name: string) => unknown) => () =>
    run(
      afterSelecting(async () => {
        const { timeAct, timeActName } = await api.call('tae/view/panels', { view: view.view })
        if (timeAct !== null) await act(timeAct, timeActName ?? '')
      }),
    )
  const actions: TimeActActions = {
    duplicate: onShown((timeAct) => api.startTask('tae/time-act/duplicate', { view: view.view, timeAct }).done),
    remove: onShown((timeAct) => api.call('tae/time-act/delete', { view: view.view, timeAct })),
    rename: onShown((timeAct, name) => void (renamed = { timeAct, name })),
    revert: onShown((timeAct) => api.call('tae/time-act/revert', { view: view.view, timeAct })),
    restore: onShown((timeAct) => api.call('tae/time-act/restore-animations', { view: view.view, timeAct })),
    register: onShown(async (timeAct) => {
      const link = await api.call('tae/registration', { timeAct, animation: null })
      if (link) await navigate(link, api.id)
    }),
    importFile: onShown((timeAct) => importTimeAct(api, view.view, timeAct)),
    exportFile: onShown((timeAct) => exportTimeAct(api, timeAct)),
  }
  const aliasStyle = $derived(
    aliasMode(
      settings.values.TimeActEditor_TimeAct_List_Truncate_Aliases,
      settings.values.Interface_Alias_Wordwrap_Model_Editor ?? true,
    ),
  )
</script>

{#snippet line(row: ListRow)}
  {const [name = '', alias = '', star = '', count = ''] = $derived(row.cells)}
  <span class="name" {@attach tooltip(count ? t('TAE_SelectionWindow_Entry_Details', name, count) : undefined)}>
    <VanillaMark status={row.vanilla} enabled={markers}>{name}{star}</VanillaMark>
  </span>
  {#if settings.values.TimeActEditor_TimeAct_List_Display_Aliases}
    <Alias text={alias} mode={aliasStyle} />
  {/if}
{/snippet}

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel}
  <div class="panel">
    <Header
      title={t('TAE_SelectionWindow_List_Header')}
      cog={() => timeActCog(settings, jump)}
      bind:filter
      onleave={() => list?.focus()}
    >
      <IconButton
        icon="Flag"
        label={t('TAE_Editor_Options_Vanilla_Markers')}
        tip={t('TAE_Editor_Options_Vanilla_Markers_TT')}
        pressed={markers}
        onclick={() => settings.set({ TimeActEditor_Display_Vanilla_Markers: !markers })}
      />
      <IconButton
        icon="Crosshairs"
        label={t('TAE_SelectionWindow_Scroll_To_Selected_TT')}
        disabled={!jump}
        onclick={jump}
      />
    </Header>
    {#if panel.warning}<p class="warning" role="status">{panel.warning}</p>{/if}
    <VirtualList
      wrap={aliasStyle === 'wrap'}
      bind:this={list}
      source="tae/time-acts"
      args={{ view: view.view, source: panel.source, filter: filter.text, exact: filter.exact }}
      label={t('TAE_SelectionWindow_List_Header')}
      row={line}
      multiple={false}
      {active}
      outdated={timeActs.outdated}
      menu={(row) => timeActMenu(row, panel, settings, actions)}
    >
      {#snippet empty()}{#if filter.text}<EmptyState title={t('KIT_No_Matches')} />{/if}{/snippet}
    </VirtualList>
  </div>
{/if}

{#if renamed && panel}
  {const { timeAct, name } = $derived(renamed)}
  <NameDialog
    title={t('TAE_SelectionWindow_Context_Rename')}
    text={t('TAE_Rename_Text', name)}
    tip={t('TAE_Rename_TT', panel.nameMask)}
    value={name}
    apply={t('TAE_SelectionWindow_Context_Rename')}
    check={async (text) => ({
      refusal: await api.call('tae/time-act/check-name', { timeAct, name: text }),
      isSame: text.trim() === name,
    })}
    onapply={(text) => api.call('tae/time-act/rename', { view: view.view, timeAct, name: text })}
    onclose={() => (renamed = undefined)}
  />
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .name {
    flex: none;
  }

  .warning {
    margin: 0;
    padding: 0 0.4rem 0.3rem;
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
