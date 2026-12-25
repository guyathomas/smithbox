<!-- The cuts of the selected cutscene, the map behind it, and the cutscenes of the project (`CutsceneListView.cs`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource, type ListRow } from '$lib/api'
  import {
    Alias,
    Combo,
    EmptyState,
    ErrorPanel,
    Icon,
    IconButton,
    Menu,
    SearchField,
    t,
    tooltip,
    VanillaMark,
    VirtualList,
    type MenuItem,
  } from '$lib/kit'
  import { defineMenus, defineShortcuts, settingsOf } from '$lib/shell'
  import type { CutsceneNaming } from '../../../bindings/ed-cutscene/ui'
  import LengthDialog from './LengthDialog.svelte'
  import { cameraMenu, cutMenu, fileMenu, listCog, newFiles, settingKeys, viewMenu, type ListActions } from './menus'
  import NameDialog from './NameDialog.svelte'
  import { copyText, run, short, useCutscenes } from './shared.svelte'

  const cutscenes = useCutscenes()
  const { api, view, answer, listOutdated, ofView } = cutscenes
  const settings = settingsOf(settingKeys)
  const panel = $derived(cutscenes.panel)
  const shown = $derived(panel?.cutscene ?? undefined)
  const cut = $derived(panel?.cut ?? undefined)
  let files = $state<ReturnType<typeof VirtualList>>()

  $effect(() => view.describe(shown?.name ?? ''))

  const menu = resource(
    () => {
      const cutscene = shown?.doc
      return cutscene === undefined
        ? Promise.resolve(undefined)
        : api.call('cutscene/files/menu', { ...ofView(), cutscene })
    },
    { outdated: (event) => event.kind === 'doc-changed' && event.project === api.id },
  )
  const maps = resource(() => api.call('cutscene/maps'))
  const mapChoices = $derived([
    { value: '', label: t('CUTSCENE_List_Map_None') },
    ...(maps.value ?? []).map((map) => ({
      value: map,
      label: map === shown?.impliedMap ? `${map}  (${t('CUTSCENE_List_Map_Implied')})` : map,
    })),
  ])

  // Rust compares files with the game's in the background, and there is no event for each
  $effect(() => {
    let seen: number | undefined
    const timer = setInterval(async () => {
      if (!view.current || document.hidden) return
      const now = await api.call('cutscene/files/status-version').catch(() => seen)
      if (now !== seen) files?.refresh()
      seen = now
    }, 2000)
    return () => clearInterval(timer)
  })

  // What the menus and the keys do

  let asking = $state.raw<{ naming: CutsceneNaming; cutscene: number; cut: number | null }>()
  let resizing = $state.raw<{ cutscene: number; cut: NonNullable<typeof cut> }>()

  const ask: ListActions['ask'] = (naming, cutscene, cut) => void (asking = { naming, cutscene, cut: cut ?? null })
  const act: ListActions = {
    ask,
    copyFile: (cutscene) => run(api.call('cutscene/files/copy', { ...ofView(), cutscene })),
    pasteFile: () => panel?.copiedFile && ask('PasteFile', panel.copiedFile.cutscene),
    deleteFile: (cutscene) => run(api.startTask('cutscene/files/delete', { ...ofView(), cutscene }).done),
    copyName: copyText,
    copyCut: (cutscene, cut) => run(api.call('cutscene/cuts/copy', { ...ofView(), cutscene, cut })),
    pasteCut: (cutscene, cut) => ask('PasteCut', cutscene, cut),
    deleteCut: (cutscene, cut) => run(api.call('cutscene/cuts/delete', { ...ofView(), cutscene, cut })),
    changeLength: (cutscene, id) => {
      if (cut?.id === id) resizing = { cutscene, cut }
    },
  }

  /** The list that was used last, which the keys are for. */
  let section = $state<'files' | 'cuts'>('files')
  const context = 'cutscene/list'
  defineShortcuts([
    {
      id: 'Copy',
      context,
      run: () => {
        if (!shown) return false
        if (section === 'files') act.copyFile(shown.doc)
        else if (cut) act.copyCut(shown.doc, cut.id)
      },
    },
    {
      id: 'Paste',
      context,
      run: () => {
        if (section === 'files' && panel?.copiedFile) act.pasteFile()
        else if (section === 'cuts' && panel?.copiedCut && shown && cut) act.pasteCut(shown.doc, cut.id)
        else return false
      },
    },
    {
      id: 'Delete',
      context,
      run: () => {
        if (!shown || !menu.value) return false
        if (section === 'files' && !menu.value.deleteRefusal) act.deleteFile(shown.doc)
        else if (section === 'cuts' && cut && !menu.value.cutDeleteRefusal) act.deleteCut(shown.doc, cut.id)
      },
    },
  ])

  defineMenus({
    editor: 'cutscene',
    file: () => (panel ? newFiles(panel, act) : []),
    view: () => viewMenu(settings, !!cut, () => run(api.call('cutscene/view/log', ofView()))),
    more: [{ label: 'CUTSCENE_Menu_Camera', items: () => cameraMenu(settings) }],
  })

  const cog = (): MenuItem[] => {
    if (!panel) return []
    return [...(shown ? fileMenu(shown, panel, menu.value, act) : newFiles(panel, act)), ...listCog(settings)]
  }
  const create = (naming: CutsceneNaming) => () => panel?.beside != null && ask(naming, panel.beside)

  // A right click selects the row first, so both menus are for what is selected
  const rowMenu = (row: ListRow | undefined) =>
    row && panel ? fileMenu({ doc: row.id, name: row.cells[0] ?? '' }, panel, menu.value, act) : []
  const menuOfCut = (row: ListRow | undefined) =>
    row && panel && shown ? cutMenu(shown.doc, row.id, panel, menu.value, act) : []

  /** As high as the cuts are, up to a third of the panel. */
  let cutCount = $state<number>()
  const cutHeight = $derived(`${Math.min(Math.max(cutCount ?? 1, 1), 10) * 1.6 + 0.2}rem`)
  // The count of another cutscene would make the list jump
  const doc = $derived(shown?.doc)
  $effect(() => {
    void doc
    untrack(() => (cutCount = undefined))
  })
</script>

{#snippet cutRow(row: ListRow)}
  {const [name = '', frames, seconds] = $derived(row.cells)}
  {name}<span class="muted">({frames} f, {seconds} s)</span>
{/snippet}

{#snippet fileRow(row: ListRow)}
  {const [name = '', alias, unsaved, isReverting, isNew] = $derived(row.cells)}
  <span class="name" {@attach tooltip(isNew ? t('CUTSCENE_File_New_TT') : undefined)}>
    <VanillaMark status={row.vanilla}>{name}{unsaved}</VanillaMark>
  </span>
  {#if isReverting}
    <span class="reverting" {@attach tooltip(t('CUTSCENE_File_Reverting_TT'))}><Icon name="Undo" /></span>
  {/if}
  {#if alias && settings.values.CutsceneEditor_List_Display_Aliases}
    <Alias text={alias} mode={settings.values.CutsceneEditor_List_Truncate_Aliases ? 'cut' : 'full'} />
  {/if}
{/snippet}

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel}
  <div class="panel">
    <div class="top">
      <Menu icon="Cogs" label={t('EDITOR_CogMenu_TT')} items={cog} />
      <div class="search">
        <SearchField
          value={panel.search.text}
          exact={panel.search.exact}
          onfilter={(text, exact) =>
            api.call('cutscene/view/search', { ...ofView(), what: 'Cutscenes', search: { text, exact } })}
          onleave={() => files?.focus()}
          label={t('CUTSCENE_List_Filter_Hint')}
          placeholder={t('CUTSCENE_List_Filter_Hint')}
        />
      </div>
      <IconButton
        icon="Plus"
        label={t('CUTSCENE_File_New')}
        tip={t('CUTSCENE_Menu_New_TT')}
        disabled={panel.beside === null}
        onclick={create('NewFile')}
      />
      <IconButton
        icon="Clone"
        label={t('CUTSCENE_File_New_Starter')}
        tip={t('CUTSCENE_File_New_Starter_TT')}
        disabled={panel.beside === null}
        onclick={create('StarterFile')}
      />
    </div>
    {#if shown?.isRead}
      <h3>{t('CUTSCENE_List_Cuts', shown.name)}</h3>
      <div class="cuts" style:height={cutHeight} onpointerdowncapture={() => void (section = 'cuts')}>
        <VirtualList
          bind:count={cutCount}
          source="cutscene/cuts"
          args={ofView()}
          label={t('CUTSCENE_List_Cuts', shown.name)}
          row={cutRow}
          multiple={false}
          active={cut?.id}
          outdated={listOutdated}
          menu={menuOfCut}
        />
      </div>
      <h3>{t('CUTSCENE_List_Map')}</h3>
      <div class="map">
        {#if maps.value?.length === 0}
          <p class="muted">{t('CUTSCENE_List_Map_Unavailable')}</p>
        {:else}
          <Combo
            value={shown.map ?? ''}
            options={mapChoices}
            label={t('CUTSCENE_List_Map')}
            onselect={(map) => api.call('cutscene/view/map', { ...ofView(), map: map || null })}
          />
          {#if shown.impliedMap === null}<p class="muted">{t('CUTSCENE_List_Map_Open_World')}</p>{/if}
        {/if}
      </div>
    {:else if shown?.error}
      <p class="problem" role="alert" {@attach tooltip(shown.error.details ?? undefined)}>{shown.error.message}</p>
    {:else if shown}
      <p class="muted">{t('CUTSCENE_Timeline_Building', shown.name)}</p>
    {/if}
    <h3>{t('CUTSCENE_List_Cutscenes', short(panel.count, 0))}</h3>
    <div class="files" onpointerdowncapture={() => void (section = 'files')}>
      <VirtualList
        bind:this={files}
        source="cutscene/files"
        args={ofView()}
        label={t('CUTSCENE_Window_List')}
        row={fileRow}
        multiple={false}
        active={shown?.id}
        outdated={listOutdated}
        menu={rowMenu}
      >
        {#snippet empty()}<EmptyState title={t('KIT_No_Matches')} />{/snippet}
      </VirtualList>
    </div>
  </div>
  {#if asking}
    <NameDialog {api} view={view.view} {...asking} onclose={() => (asking = undefined)} />
  {/if}
  {#if resizing}
    <LengthDialog {api} view={view.view} {...resizing} onclose={() => (resizing = undefined)} />
  {/if}
{/if}

<style>
  .panel,
  .files {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .top {
    display: flex;
    align-items: flex-start;
    gap: 0.3rem;
    padding: 0.3rem;
  }

  .search {
    flex: 1;
    min-width: 0;
  }

  .cuts {
    display: flex;
    flex: none;
    flex-direction: column;
    max-height: 33%;
  }

  .map {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    padding: 0 0.3rem;
  }

  .files {
    flex: 1;
  }

  h3,
  p {
    margin: 0.3rem;
    font-size: inherit;
    overflow-wrap: anywhere;
  }

  .map p {
    margin: 0;
  }

  .name,
  .reverting {
    flex: none;
  }

  .muted {
    color: var(--kit-muted);
  }

  .reverting,
  .problem {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
