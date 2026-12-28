<!-- The maps of the game and the project (`MapListView.cs`): the open ones, the pinned ones and the others. -->
<script lang="ts">
  import { resource, type ListRow } from '$lib/api'
  import {
    afterSelecting,
    Alias,
    aliasMode,
    look,
    confirm,
    EmptyState,
    ErrorPanel,
    IconButton,
    Progress,
    t,
    tooltip,
    VanillaMark,
    VirtualList,
    type MenuItem,
  } from '$lib/kit'
  import { openPanel, openTool } from '$lib/shell'
  import type { MapListFilter } from '../../../bindings/ed-map/page'
  import { askAboutMissing, saveMaps, unloadAll, unloadMaps } from './files'
  import FilterDialog from './FilterDialog.svelte'
  import Header from './Header.svelte'
  import { searchMaps } from '../query/find'
  import { loadingOf, mapMenu, mapsCog, type MapActions, type Narrowed } from './menus'
  import { copyText, isOf, run, useMaps, useSettings } from './shared.svelte'

  const { api, view, shared } = useMaps()
  const settings = useSettings()
  const title = $derived(t('MAP_Window_Map_List'))
  const world = resource(() => api.call('map/world/game'))
  let list = $state<ReturnType<typeof VirtualList>>()
  let search = $state.raw({ text: '', exact: false })
  let narrowed = $state.raw<Narrowed>({ filter: null, hiddenVariations: [], onlyVariations: false })
  const args = $derived({ view: view.view, ...search, ...narrowed })

  const info = resource(() => api.call('map/list/info', args), {
    outdated: (event) =>
      (isOf(event, api.id) && event.kind === 'view-changed' && event.change !== 'Selection') ||
      event.kind === 'settings-changed' ||
      event.kind === 'locale-changed' ||
      (event.kind === 'files-changed' && event.project === api.id),
  })
  const loading = $derived(info.value && loadingOf(info.value))
  // There is no event for each file that is compared with the game's
  const comparesFiles = $derived(/(^|[\s+|!])(modified|added|unmodified|vanilla)\b/i.test(search.text))
  $effect(() => {
    if (!comparesFiles && !settings.values.MapEditor_Vanilla_Highlight) return
    const timer = setInterval(() => void info.refresh(), 1000)
    return () => clearInterval(timer)
  })
  let version: number | undefined
  $effect(() => {
    const next = info.value?.statusVersion
    if (version !== undefined && next !== undefined && next !== version) void list?.refresh()
    version = next
  })

  // Also saves of the shell can fail because of a name
  const saved = resource(() => api.call('map/maps', { view: view.view }), {
    outdated: (event) => isOf(event, api.id, view.view) && event.kind === 'view-changed' && event.change === 'Active',
  })
  const told = new Set<number>()
  $effect(() => {
    for (const { state, open } of saved.value ?? []) {
      const error = open?.saveError
      // Each view tells about its own
      if (!error?.missing || error.attempt === null || state === 'OpenElsewhere' || told.has(error.attempt)) continue
      told.add(error.attempt)
      run(askAboutMissing(api, view.view, error))
      return
    }
  })

  const filters = resource(() => api.call('map/list/filters'), {
    outdated: (event) => isOf(event, api.id) && event.kind === 'view-changed' && event.change === 'Filter',
  })
  /** `filter` undefined: a new one. */
  let edited = $state.raw<{ filter: MapListFilter | undefined }>()
  async function remove({ id, name }: MapListFilter) {
    const isSure = await confirm({
      title: t('MAP_List_Filter_Delete_Title'),
      text: t('MAP_List_Filter_Delete_Text', name),
      accept: t('MAP_Options_ListFilter_Action_Delete'),
      danger: true,
    })
    if (!isSure) return
    await api.call('map/list/delete-filter', { id })
    if (narrowed.filter === id) narrowed = { ...narrowed, filter: null }
  }

  const load = (row: ListRow) => run(afterSelecting(() => api.call('map/list/load', { ...args, row: row.id })))
  function activate(row: ListRow) {
    if (settings.values.MapEditor_Map_List_Enable_Load_on_Double_Click) load(row)
  }

  async function menu(row: ListRow | undefined): Promise<MenuItem[]> {
    if (!row) return []
    const loadMaps = (maps: string[]) => api.call('map/load-all', { view: view.view, maps, preferred: null })
    const actions: MapActions = {
      load: () => load(row),
      save: (maps) => run(saveMaps(api, maps)),
      unload: (maps) => run(unloadMaps(api, maps)),
      unloadAll: () => run(unloadAll(api, view.view)),
      paste: (map) => run(api.call('map/object/paste', { map, at: null })),
      loadRelated: (maps) => run(loadRelated(maps, row)),
      loadMaps: (maps) => run(loadMaps(maps)),
      pin: (maps, pinned) => run(api.call('map/list/pin', { maps, pinned })),
      clearPins: () => run(api.call('map/list/clear-pins')),
      copy: copyText,
      search: (maps) => searchMaps(api.id, view.view, maps),
    }
    try {
      const [chosen] = await Promise.all([
        afterSelecting(() => api.call('map/list/chosen', { ...args, row: row.id })),
        shared.readClipboard(api),
      ])
      return mapMenu(chosen, row.cells[0] ?? '', shared.clipboard, actions)
    } catch (error) {
      run(Promise.reject(error))
      return []
    }
  }
  async function loadRelated(maps: string[], row: ListRow) {
    await api.call('map/list/load', { ...args, row: row.id })
    for (const map of maps) await api.call('map/load-related', { view: view.view, map })
  }
  const aliasStyle = $derived(
    aliasMode(settings.values.MapEditor_Map_List_Truncate_Aliases, look.Interface_Alias_Wordwrap_Map_Editor),
  )
</script>

{#snippet entry(row: ListRow)}
  {const [name, alias, marker, unsaved, error, kind, isLast] = $derived(row.cells)}
  <div
    class={['map', kind, { failed: !!error, last: !!isLast }]}
    {@attach tooltip(error ? { text: t('MAP_List_Save_Failed_TT', error), wide: true } : undefined)}
  >
    <span class="name"><VanillaMark status={row.vanilla}>{name}{unsaved ? '*' : ''}</VanillaMark></span>
    {#if marker}<span class="marker">{marker}</span>{/if}
    <Alias text={alias ?? ''} mode={aliasStyle} />
  </div>
{/snippet}

{#if info.error && !info.value}
  <ErrorPanel error={info.error} onretry={info.refresh} />
{:else}
  <div class="panel">
    <Header
      {title}
      {search}
      cog={() =>
        mapsCog(
          settings,
          filters.value ?? [],
          info.value?.special,
          narrowed,
          (to) => (narrowed = { ...narrowed, ...to }),
          { edit: (filter) => (edited = { filter }), remove: (filter) => run(remove(filter)) },
        )}
      exactTip={t('MAP_List_Filter_Exact_Match_TT')}
      onsearch={(text, exact) => (search = { text, exact })}
      onleave={() => list?.focus()}
    >
      {#if world.value}
        <IconButton
          icon="Th"
          label={t(
            settings.values.MapEditor_Display_Tile_Outlines ? 'MAP_Tile_Outline_Hide_TT' : 'MAP_Tile_Outline_Show_TT',
          )}
          pressed={settings.values.MapEditor_Display_Tile_Outlines}
          onclick={() =>
            settings.set({ MapEditor_Display_Tile_Outlines: !settings.values.MapEditor_Display_Tile_Outlines })}
          oncontextmenu={(e) => {
            e.preventDefault()
            openTool('map/overlays')
          }}
        />
        <IconButton
          icon="MapO"
          label={t('MAP_MapInfo_Window_Title')}
          onclick={() => openPanel('map/world', { view: view.view })}
        />
      {/if}
    </Header>
    {#if loading}
      <div class="line" {@attach tooltip({ text: loading.tip, wide: true })}>
        <Progress value={loading.value} label={loading.label} />
      </div>
    {/if}
    {#if info.value?.badPatterns.length}
      <p class="warning">{t('MAP_List_Filter_Bad_Patterns', info.value.badPatterns.join(', '))}</p>
    {/if}
    {#if info.value?.isNarrowed}
      {const { shown, total } = $derived(info.value)}
      <p role="status">{shown ? t('MAP_List_Match_Count', shown, total) : t('MAP_List_No_Matches')}</p>
    {/if}
    <VirtualList
      wrap={aliasStyle === 'wrap'}
      bind:this={list}
      source="map/list"
      {args}
      label={title}
      row={entry}
      outdated={(event, docs) => {
        if (event.kind === 'settings-changed' || event.kind === 'locale-changed') return 'list'
        if (event.kind === 'doc-changed' && event.project === api.id)
          return event.docs.some((doc) => docs.includes(doc)) ? 'rows' : undefined
        if (isOf(event, api.id)) return event.kind === 'view-changed' && event.change === 'Selection' ? 'rows' : 'list'
        return event.kind === 'files-changed' && event.project === api.id ? 'list' : undefined
      }}
      onactivate={activate}
      {menu}
    >
      {#snippet empty()}
        {#if info.value && !info.value.isNarrowed}<EmptyState title={t('MAP_List_Empty')} />{/if}
      {/snippet}
    </VirtualList>
  </div>
{/if}

{#if edited}
  <FilterDialog
    filter={edited.filter}
    onsaved={(id) => (narrowed = { ...narrowed, filter: id })}
    onclose={() => (edited = undefined)}
  />
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .line {
    padding: 0 0.5rem 0.3rem;
  }

  p {
    margin: 0;
    padding: 0 0.5rem 0.3rem;
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .map {
    display: flex;
    flex: 1;
    gap: 0.5rem;
    align-items: center;
    align-self: stretch;
    min-width: 0;
  }

  .name {
    flex: none;
  }

  .marker {
    flex: none;
    color: var(--kit-muted);
  }

  .open .name {
    color: var(--ImGui_AliasName_Text);
  }

  .failed .name {
    color: var(--ImGui_Invalid_Text_Color);
  }

  .last {
    border-bottom: 1px solid var(--kit-line);
  }
</style>
