<!-- The characters, assets and behavior files with time acts. A click opens one in this view. -->
<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte'
  import type { ListRow } from '$lib/api'
  import { Alias, confirm, EmptyState, ErrorPanel, IconButton, t, Tabs, tooltip, VirtualList } from '$lib/kit'
  import { mergeFromFile } from '$lib/merge/from-file'
  import { defineMenus, openTool, settingsOf, shell } from '$lib/shell'
  import { showLinkedView } from '$lib/shell/linked-view'
  import type { SourceKind } from '../../../bindings/ed-tae/ui'
  import Header from './Header.svelte'
  import { saveSettings, settingKeys, sourceCog } from './menus'
  import { run, sourcesOutdated, useTimeActs } from './shared.svelte'

  const { api, view, answer } = useTimeActs()
  const panel = $derived(answer.value)
  const settings = settingsOf(settingKeys)
  let filter = $state.raw({ text: '', exact: false })
  let tab = $state<SourceKind>('Character')
  let list = $state<ReturnType<typeof VirtualList>>()

  $effect(() => view.describe(panel?.sourceName ?? ''))
  const source = $derived(panel?.source ?? undefined)
  const kind = $derived(panel?.kind)
  // SelectSource can activate the owner of an already open source behind a different set of tabs.
  // Verify the current owner again in case another selection was made while this panel refreshed.
  let followed = 0
  onDestroy(() => (followed = Number.POSITIVE_INFINITY))
  async function focusOwner(request: number, name: string) {
    if (request <= followed) return
    followed = request
    const owner = view.view
    if (shell.selected !== api.id || shell.editor !== 'tae') return
    const before = shell.dock?.view
    const current = (await api.call('tae/views')).find(({ active }) => active)
    if (followed !== request || panel?.focusRequest !== request || before !== shell.dock?.view) return
    if (current?.view !== owner || current.shown !== name || view.view !== owner) return
    showLinkedView(api.id, owner, 'tae/animations', [
      'tae/sources',
      'tae/time-acts',
      'tae/graph',
      'tae/viewport',
      'tae/properties',
    ])
  }
  $effect(() => {
    const request = panel?.focusRequest
    const name = panel?.sourceName
    if (request && name && !answer.loading) untrack(() => run(focusOwner(request, name)))
  })
  // A link or a search can show one of another tab
  $effect(() => {
    if (source !== undefined && kind) tab = kind
  })
  const jump = $derived(source === undefined ? undefined : () => run(showSelected(source)))
  async function showSelected(id: number) {
    if (kind) tab = kind
    await tick()
    await list?.reveal(id)
  }

  const tabs = $derived([
    { id: 'Character', label: t('TAE_SourceWindow_Tab_Characters') },
    { id: 'Asset', label: t(panel?.hasAssets ? 'TAE_SourceWindow_Tab_Assets' : 'TAE_SourceWindow_Tab_Objects') },
    ...(panel?.hasBehaviors
      ? [{ id: 'Behavior', label: t('TAE_SourceWindow_Tab_Behavior'), tip: t('TAE_SourceWindow_Tab_Behavior_TT') }]
      : []),
  ])

  async function undoAll() {
    const { undo } = await api.call('edit/steps', view.history)
    const oldest = undo.at(-1)
    if (!oldest) return
    const title = t('EDITOR_Menubar_Action_Undo_All')
    if (await confirm({ title, text: t('TAE_Undo_All_Prompt', undo.length), accept: title, danger: true })) {
      await api.call('edit/undo-to', { ...view.history, step: oldest.id })
    }
  }
  defineMenus({
    editor: 'tae',
    file: () => [
      mergeFromFile(api, view, 'tae', 'TimeActEditor', 'TAE_Merge_From_File_Action', [
        'tae',
        'anibnd',
        'objbnd',
        'geombnd',
        'behbnd',
        'dcx',
      ]),
      ...saveSettings(settings, panel?.canSaveDeflate ?? false),
    ],
    edit: () => [
      { label: `${t('EDITOR_Menubar_Action_Undo_All')}...`, onselect: () => run(undoAll()) },
      '-',
      {
        label: t('TAE_Editor_Edit_History'),
        tip: t('TAE_Editor_Edit_History_TT'),
        onselect: () => openTool('tae/history'),
      },
    ],
  })
</script>

{#snippet line(row: ListRow)}
  {const [name = '', alias = '', star = '', other = ''] = $derived(row.cells)}
  <span class="name" {@attach tooltip(other ? t('TAE_SourceWindow_Open_In_Other_View_TT', other) : undefined)}>
    {name}{star}{other && ` [${other}]`}
  </span>
  {#if settings.values.TimeActEditor_Source_List_Display_Aliases}
    <Alias text={alias} mode={settings.values.TimeActEditor_Source_List_Truncate_Aliases ? 'cut' : 'full'} />
  {/if}
{/snippet}

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel}
  <div class="panel">
    <Header
      title={t('TAE_SourceWindow_List_Header')}
      cog={() => sourceCog(settings, jump)}
      bind:filter
      onleave={() => list?.focus()}
    >
      <IconButton
        icon="Crosshairs"
        label={t('TAE_SourceWindow_Scroll_To_Selected_TT')}
        disabled={!jump}
        onclick={jump}
      />
    </Header>
    {#if panel.scanned < panel.toScan}
      <p role="status">{t('TAE_SourceWindow_Scanning', panel.scanned, panel.toScan)}</p>
    {/if}
    <Tabs
      label={t('TAE_SourceWindow_List_Header')}
      {tabs}
      bind:selected={() => tab, (chosen) => (tab = chosen as SourceKind)}
    >
      {#snippet children(kind)}
        <VirtualList
          bind:this={list}
          source="tae/sources"
          args={{ view: view.view, kind, filter: filter.text, exact: filter.exact }}
          label={t('TAE_SourceWindow_List_Header')}
          row={line}
          multiple={false}
          active={source}
          outdated={sourcesOutdated(api.id)}
        >
          {#snippet empty()}{#if filter.text}<EmptyState title={t('KIT_No_Matches')} />{/if}{/snippet}
        </VirtualList>
      {/snippet}
    </Tabs>
  </div>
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

  p {
    margin: 0;
    padding: 0 0.4rem 0.3rem;
    color: var(--kit-muted);
  }
</style>
