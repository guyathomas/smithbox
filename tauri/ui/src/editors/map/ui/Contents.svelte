<!-- What is in the map that the view shows (`MapContentView.cs`). -->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte'
  import { onEvent, resource, type ListRow } from '$lib/api'
  import {
    afterSelecting,
    Alias,
    EmptyState,
    ErrorPanel,
    HelpButton,
    Icon,
    IconButton,
    t,
    tooltip,
    Tree,
    VanillaMark,
    type MenuItem,
  } from '$lib/kit'
  import { defineMenus, defineShortcuts, openPanel, openTool, shell } from '$lib/shell'
  import { showLinkedView } from '$lib/shell/linked-view'
  import type { CreatableType, MapJump } from '../../../bindings/ed-map/page'
  import { actionsOf, deleteObjects } from './actions'
  import { install as selectionMenu } from '../../maptools/selection/actions.svelte'
  import { install as displayKeys } from '../../maptools/display/actions'
  import { install as transformKeys } from '../../maptools/transform/shared'
  import { install as visibilityKeys } from '../../maptools/visibility/shared'
  import Header from './Header.svelte'
  import { contentsCog, editItems, item, orderItems, orders, pasteItems, saveSettings } from './menus'
  import { checkNow } from './save-check.svelte'
  import { problemText, searchHelp } from './search-texts'
  import { copyText, isOf, run, useMaps, useSelection, useSettings } from './shared.svelte'
  import ToMap from './ToMap.svelte'
  import { searchMaps } from '../query/find'
  import GridDialog from '../selection/GridDialog.svelte'
  import MatchingDialog from '../selection/MatchingDialog.svelte'
  import {
    nameItems,
    selectionActions,
    selectionItems,
    selectionShortcuts,
    type SelectionDialog,
  } from '../selection/actions'

  const { api, view, shared } = useMaps()
  displayKeys(api, () => view.view)
  const transform = transformKeys(api, () => view.view)
  const visibility = visibilityKeys(api, () => view.view)
  const settings = useSettings()
  const title = $derived(t('MAP_Window_Map_Contents'))
  let list = $state<ReturnType<typeof Tree>>()
  let search = $state.raw({ text: '', exact: false })
  let flat = $state(false)
  const args = $derived({ view: view.view, ...search, flat })

  const answer = resource(() => api.call('map/contents/info', args), {
    outdated: (event, value) =>
      (isOf(event, api.id, view.view) && event.kind === 'view-changed' && event.change !== 'Selection') ||
      event.kind === 'settings-changed' ||
      event.kind === 'locale-changed' ||
      (event.kind === 'doc-changed' && event.project === api.id && !!value && event.docs.includes(value.map)),
  })
  const info = $derived(answer.value ?? undefined)
  const companions = resource(async () => {
    const current = info
    if (!current) return undefined
    const target = (await api.call('map/create/maps', view.view)).find((one) => one.target.map === current.map)?.target
    if (!target) return undefined
    const entries = await api.call('map/create/targets', target)
    return { target, entries: entries.filter((item) => item.parent !== null) }
  })
  $effect(() => view.describe(info?.name ?? ''))
  $effect(() => {
    if (info?.needsVanilla) shared.prepareVanilla(api, info.map)
  })
  const selection = useSelection(api, () => view.view)
  const selected = $derived(selection.value?.objects.length ?? 0)
  const variants = resource(() => api.call('map/variant/supported'))
  const variant = resource(
    async () =>
      variants.value && selection.value?.objects.length ? api.call('map/variant/selected', view.view) : null,
    { outdated: (event) => event.kind === 'doc-changed' && event.project === api.id },
  )

  // The copied objects are from maps that can be closed since
  $effect(() => {
    void info
    run(shared.readClipboard(api))
  })

  /** Opens what the object is under. */
  async function reveal(object: number | null) {
    const row = await api.call('map/contents/reveal', { ...args, object })
    if (row !== null) await list?.reveal(row)
  }

  // The selection arrives when the map finishes loading. Its owner can be behind another tab.
  // Fold changes refresh the tree while this is in flight, but a new selection supersedes it.
  let round = 0
  let opened = $state<number>()
  const jump = $derived(selection.value?.jump)
  const active = $derived(jump && jump.request === opened ? jump.object : undefined)
  const stop = onEvent('view-changed', (event) => {
    if (event.project === api.id && event.editor === 'map' && ['Selection', 'Closed'].includes(event.change)) round++
  })
  onDestroy(() => {
    round++
    stop()
  })
  async function follow({ request, object }: MapJump) {
    if (request <= shared.lastJump) return
    shared.lastJump = request
    const owner = view.view
    const mine = ++round
    const current = () => shell.selected === api.id && shell.editor === 'map' && view.view === owner
    if (!current()) return
    const row = await api.call('map/contents/reveal', { ...args, text: '', request, object })
    if (row === null || mine !== round || !current() || shared.lastJump !== request || jump?.request !== request) return
    if (!showLinkedView(api.id, owner, 'map/contents', ['map/maps', 'map/properties', 'map/viewport'])) return
    if (search.text) search = { ...search, text: '' }
    // Tree retries the active row when the unfolded list arrives.
    opened = request
  }
  $effect(() => {
    const target = jump
    if (target && !selection.loading) untrack(() => run(follow(target)))
  })

  $effect(() => {
    const wanted = shared.wanted[view.view]
    if (!wanted) return
    shared.wanted[view.view] = undefined
    untrack(() => run(reveal(wanted.object)))
  })

  let toMap = $state<'duplicate' | 'move'>()
  const act = actionsOf(
    api,
    () => view.view,
    (how) => (toMap = how),
  )
  const show = (visible: boolean, object: number | null = null, sameType = false) =>
    run(api.call('map/contents/set-visible', { view: view.view, object, sameType, visible }))

  let dialog = $state<SelectionDialog>()
  const select = selectionActions(
    api,
    () => view.view,
    (name) => (dialog = name),
  )
  defineShortcuts([
    ...selectionShortcuts(select).map((shortcut) => ({ ...shortcut, context: 'map' as const })),
    { id: 'Copy', context: 'map', run: act.copy },
    { id: 'Paste', context: 'map', run: () => act.paste(info?.map) },
    { id: 'Duplicate', context: 'map', run: act.duplicate },
    { id: 'Delete', context: 'map', run: act.remove },
    { id: 'MapEditor_Duplicate_To_Map', context: 'map', run: () => act.toMap('duplicate') },
    { id: 'MapEditor_Deselect_All', context: 'map', run: act.deselect },
    { id: 'Jump', context: 'map', run: act.jump },
    ...orders.map(({ to, key }) => ({ id: key, context: 'map', repeat: true, run: () => act.reorder(to) })),
  ])
  const extra = selectionMenu(api, () => view.view)
  const target = $derived({ map: info?.map, name: info?.name })
  defineMenus({
    editor: 'map',
    file: () => saveSettings(settings, () => run(checkNow(api))),
    edit: () => {
      const none = selected ? false : t('MAP_Actions_Nothing_Selected')
      const noOrder = selection.value?.hasOrder ? false : t('MAP_Actions_Reorder_Nothing_Reorderable')
      return [
        ...editItems(act, none, shared.clipboard, target),
        '-',
        ...orderItems(act, noOrder),
        ...(selected ? selectionItems(select, null) : []),
        ...extra(none),
        ...transform(none),
        visibility(none),
        '-',
        item('MAP_Actions_Go_To', act.jump, {
          tip: t('MAP_Actions_Go_To_TT'),
          disabled: none,
          shortcut: 'Jump',
        }),
        item('MAP_Actions_Deselect', act.deselect, { disabled: none, shortcut: 'MapEditor_Deselect_All' }),
      ]
    },
  })

  const create = ({ kind, class: name }: CreatableType) =>
    info && run(api.call('map/object/create', { map: info.map, kind, class: name, fields: [], at: null }))

  function companionItems(row: ListRow): MenuItem[] {
    const data = companions.value
    if (!data || data.target.map !== info?.map || data.target.view !== view.view) return []
    const [, , what, kind, , , , , name] = row.cells
    const matches = data.entries.filter((entry) => {
      if (what === 'object') return kind === 'MapLimitArea' && entry.kind === 'MapLimitEdge' && entry.parent === row.id
      if (what === 'file') return entry.parent === row.id
      if (what === 'type') return entry.kind === kind && entry.class === name
      return what === 'category' && entry.kind === kind
    })
    if (!matches.length) return []
    const items = matches.map((destination) => ({
      label: destination.file && what !== 'file' ? destination.class + ' · ' + destination.file : destination.class,
      onselect: () => run(api.call('map/create/blank', { target: data.target, destination })),
    }))
    const first = items[0]
    return first && items.length === 1
      ? [item('MAP_Contents_Create', first.onselect, { tip: first.label }), '-']
      : [{ label: t('MAP_Contents_Create'), items }, '-']
  }

  /** Of the types that a category doesn't have yet, or of one type. */
  function createItems(row: ListRow): MenuItem[] {
    const [, , what, kind, , , , , name] = row.cells
    const ofKind = info?.creatable.filter((one) => one.kind === kind) ?? []
    if (what === 'type') {
      const type = ofKind.find((one) => one.class === name)
      return type ? [item('MAP_Contents_Create', () => create(type)), '-'] : []
    }
    const others = what === 'category' ? ofKind.filter(({ isThere }) => !isThere) : []
    if (!others.length) return []
    return [
      {
        label: t('MAP_Contents_Create'),
        items: others.map((type) => ({ label: type.class, onselect: () => create(type) })),
      },
      '-',
    ]
  }

  async function withGroup(row: ListRow, act: (group: { objects: number[]; deletable: number[] }) => Promise<unknown>) {
    await act(await api.call('map/contents/group', { ...args, row: row.id }))
  }
  function groupMenu(row: ListRow): MenuItem[] {
    const count = Number(row.cells[6] || 0)
    const deletable = Number(row.cells[7] || 0)
    return [
      ...createItems(row),
      ...companionItems(row),
      item(
        'MAP_Contents_Select_All',
        () =>
          run(withGroup(row, ({ objects }) => api.call('map/select', { view: view.view, objects, mode: 'Replace' }))),
        { tip: t('MAP_Contents_Select_All_TT', count), disabled: !count },
      ),
      item('MAP_Contents_Delete_All', () => run(withGroup(row, (group) => deleteObjects(api, group.deletable))), {
        tip: t('MAP_Contents_Delete_All_TT', deletable),
        disabled: !deletable,
        danger: true,
      }),
    ]
  }
  async function mapMenu(): Promise<MenuItem[]> {
    const current = info
    if (!current) return []
    const hasNames = await api.call('map/names/available')
    return [
      item('MAP_List_Copy_Map_ID', () => copyText(current.name)),
      item('MAP_List_Copy_Map_Name', () => copyText(current.alias)),
      item('MAPQRY_Add_Map', () => searchMaps(api.id, view.view, [current.name]), { tip: t('MAPQRY_Add_Map_TT') }),
      ...(hasNames ? [nameItems(api, view.view)] : []),
      ...(shared.clipboard.count ? ['-' as const, ...pasteItems(act, shared.clipboard, target)] : []),
    ]
  }
  async function menu(row: ListRow | undefined): Promise<MenuItem[]> {
    if (!row) return []
    const [, , what, kind] = row.cells
    if (what === 'map') return mapMenu()
    if (what !== 'object') return groupMenu(row)
    return objectMenu(kind === 'Part' || kind === 'Region' || kind === 'Event', row)
  }

  async function objectMenu(hasOrder: boolean, row?: ListRow): Promise<MenuItem[]> {
    const about = await afterSelecting(() => api.call('map/selection/about', { view: view.view }))
    const model = !variant.loading && !variant.error && variant.value?.model
    return [
      ...(row ? companionItems(row) : []),
      ...(hasOrder ? [...orderItems(act, false), '-' as const] : []),
      ...editItems(act, false, shared.clipboard, target),
      ...selectionItems(select, about),
      ...extra(false),
      ...transform(false, row?.cells[3] === 'Part' && row.cells[8] === 'Asset'),
      visibility(false),
      ...(model
        ? [
            item(
              'MAP_AssetVariant_Context',
              () => {
                if (openTool('map/variant')) shared.makeVariant[view.view] = model
              },
              { tip: t('MAP_AssetVariant_Context_TT', model) },
            ),
          ]
        : []),
      '-',
      item('MAP_Actions_Go_To', act.jump, { tip: t('MAP_Actions_Go_To_TT'), shortcut: 'Jump' }),
    ]
  }

  function creationMenu(): MenuItem[] {
    const types = info?.creatable ?? []
    const kinds = new Set(types.map(({ kind }) => kind))
    const items = [...kinds].map((kind) => ({
      label: kind,
      items: types.filter((one) => one.kind === kind).map((one) => ({ label: one.class, onselect: () => create(one) })),
    }))
    return [
      { label: t('MAP_Contents_Create'), items, disabled: !items.length },
      ...pasteItems(act, shared.clipboard, target),
    ]
  }

  $effect(() => {
    const index = view.view
    const menus = { object: objectMenu, empty: creationMenu }
    shared.viewportMenus.set(index, menus)
    return () => {
      if (shared.viewportMenus.get(index) === menus) shared.viewportMenus.delete(index)
    }
  })

  const helpTexts = $derived(searchHelp())
  const cut = $derived(settings.values.MapEditor_Map_Contents_Truncate_Aliases ? 'cut' : 'full')
</script>

{#snippet entry(row: ListRow)}
  {const [label, alias, what, , hidden, unsaved] = $derived(row.cells)}
  {#if what === 'map'}<Icon name="Cube" />{/if}
  <span class={['label', { hidden, none: row.heading && row.open === null }]}>
    <VanillaMark status={row.vanilla}>{label}{unsaved ? '*' : ''}</VanillaMark>
  </span>
  <Alias text={alias ?? ''} mode={cut} />
  {#if what === 'object' && settings.values.MapEditor_MapContentList_DisplayVisibilityIcon}
    <span class="eye">
      <IconButton
        icon={hidden ? 'EyeSlash' : 'Eye'}
        label={t('MAP_Contents_Visibility', label ?? '')}
        tip={t('MAP_Contents_Visibility_TT')}
        onclick={(event) => show(!!hidden, row.id, event.shiftKey)}
      />
    </span>
  {/if}
{/snippet}

{#if answer.error && !answer.value}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else}
  <div class="panel">
    <Header
      {title}
      {search}
      cog={() =>
        contentsCog(settings, { map: !!info, lightAtlases: !!info?.hasLightAtlases }, flat, (to) => (flat = to), show)}
      exactTip={t('MAP_Contents_Filter_Exact_Match_TT')}
      onsearch={(text, exact) => (search = { text, exact })}
      onleave={() => list?.focus()}
    >
      <HelpButton title={t('MAP_Contents_Search_Help')} texts={helpTexts} />
      <IconButton
        icon="Eye"
        label={t('MAP_Contents_Show_All_Action')}
        tip={t('MAP_Contents_Show_All_Action_TT')}
        disabled={!info}
        onclick={() => show(true)}
      />
      <IconButton
        icon="EyeSlash"
        label={t('MAP_Contents_Hide_All_Action')}
        tip={t('MAP_Contents_Hide_All_Action_TT')}
        disabled={!info}
        onclick={() => show(false)}
      />
      <IconButton
        icon="Table"
        label={t('MAP_Window_Map_Data')}
        onclick={() => openPanel('map/data', { view: view.view })}
      />
    </Header>
    {#each info?.problems ?? [] as problem, at (at)}
      <p {@attach tooltip(problemText(problem))}>{problemText(problem)}</p>
    {/each}
    <Tree
      bind:this={list}
      source="map/contents"
      {active}
      {args}
      label={title}
      row={entry}
      outdated={(event, docs) => {
        // The mark of what is unsaved
        if (event.kind === 'files-changed') return event.project === api.id ? 'rows' : undefined
        if (event.kind === 'settings-changed' || event.kind === 'locale-changed') return 'list'
        if (event.kind === 'doc-changed' && event.project === api.id)
          return event.docs.some((doc) => docs.includes(doc)) ? 'list' : undefined
        if (!isOf(event, api.id, view.view) || event.kind !== 'view-changed') return undefined
        return event.change === 'Selection' ? 'rows' : 'list'
      }}
      ontoggle={(row, open) => run(api.call('map/contents/fold', { ...args, row: row.id, open }))}
      {menu}
    >
      {#snippet empty()}
        {#if answer.value === null}<EmptyState title={t('MAP_Contents_No_Map')} />{/if}
      {/snippet}
    </Tree>
  </div>
{/if}

{#if dialog === 'matching'}<MatchingDialog onclose={() => (dialog = undefined)} />{/if}
{#if dialog === 'grid'}<GridDialog onclose={() => (dialog = undefined)} />{/if}
{#if toMap}<ToMap how={toMap} onclose={() => (toMap = undefined)} />{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  p {
    margin: 0;
    padding: 0 0.5rem 0.3rem;
    color: var(--ImGui_Warning_Text_Color);
  }

  .label {
    flex: none;
    white-space: nowrap;
  }

  .hidden,
  .none {
    color: var(--kit-muted);
  }

  .eye {
    flex: none;
    margin-left: auto;
  }
</style>
