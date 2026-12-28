<!-- What is in the map that the view shows (`MapContentView.cs`). -->
<script lang="ts">
  import { onMount, untrack } from 'svelte'
  import { resource, type ListRow } from '$lib/api'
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
  import { defineMenus, defineShortcuts } from '$lib/shell'
  import type { CreatableType } from '../../../bindings/ed-map/page'
  import { actionsOf, deleteObjects } from './actions'
  import Header from './Header.svelte'
  import { searchMaps } from '../query/find'
  import {
    nameItems,
    selectionActions,
    selectionItems,
    selectionShortcuts,
    type SelectionDialog,
  } from '../selection/actions'
  import GridDialog from '../selection/GridDialog.svelte'
  import MatchingDialog from '../selection/MatchingDialog.svelte'
  import { contentsCog, editItems, item, orderItems, orders, pasteItems, saveSettings } from './menus'
  import { checkNow } from './save-check.svelte'
  import { problemText, searchHelp } from './search-texts'
  import { copyText, isOf, run, useMaps, useSelection, useSettings } from './shared.svelte'
  import ToMap from './ToMap.svelte'

  const { api, view, shared } = useMaps()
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
  $effect(() => view.describe(info?.name ?? ''))
  $effect(() => {
    if (info?.needsVanilla) void shared.readVanilla(api, info.map)
  })
  const selection = useSelection(api, () => view.view)
  const selected = $derived(selection.value?.objects.length ?? 0)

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
  let dialog = $state<SelectionDialog>()
  const select = selectionActions(
    api,
    () => view.view,
    (which) => (dialog = which),
  )
  const show = (visible: boolean, object: number | null = null, sameType = false) =>
    run(api.call('map/contents/set-visible', { view: view.view, object, sameType, visible }))

  defineShortcuts([
    { id: 'Copy', context: 'map', run: act.copy },
    { id: 'Paste', context: 'map', run: () => act.paste(info?.map) },
    { id: 'Duplicate', context: 'map', run: act.duplicate },
    { id: 'Delete', context: 'map', run: act.remove },
    { id: 'MapEditor_Duplicate_To_Map', context: 'map', run: () => act.toMap('duplicate') },
    { id: 'MapEditor_Deselect_All', context: 'map', run: act.deselect },
    { id: 'Jump', context: 'map', run: act.jump },
    { id: 'Frame', context: 'map', run: act.frame },
    ...orders.map(({ to, key }) => ({ id: key, context: 'map', repeat: true, run: () => act.reorder(to) })),
    ...selectionShortcuts(select).map((shortcut) => ({ ...shortcut, context: 'map' })),
  ])
  const frameItem = (none: false | string) =>
    item('MAP_Actions_Frame', act.frame, { tip: t('MAP_Actions_Frame_TT'), disabled: none, shortcut: 'Frame' })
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
        '-',
        item('MAP_Actions_Go_To', act.jump, {
          tip: t('MAP_Actions_Go_To_TT'),
          disabled: none,
          shortcut: 'Jump',
        }),
        frameItem(none),
        item('MAP_Actions_Deselect', act.deselect, { disabled: none, shortcut: 'MapEditor_Deselect_All' }),
      ]
    },
  })

  async function createAt(map: number, { kind, class: name }: CreatableType) {
    const at = await shared.placement(api, view.view)
    await api.call('map/object/create', { map, kind, class: name, fields: [], at })
  }
  const create = (type: CreatableType) => info && run(createAt(info.map, type))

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
    if (!info) return []
    const hasNames = await api.call('map/names/available')
    return [
      item('MAP_List_Copy_Map_ID', () => copyText(info.name)),
      item('MAP_List_Copy_Map_Name', () => copyText(info.alias)),
      item('MAPQRY_Add_Map', () => searchMaps(api.id, view.view, [info.name]), { tip: t('MAPQRY_Add_Map_TT') }),
      ...(hasNames ? [nameItems(api, view.view)] : []),
      ...(shared.clipboard.count ? ['-' as const, ...pasteItems(act, shared.clipboard, target)] : []),
    ]
  }
  /** The clicked row is selected by the time that the menu opens. */
  async function objectMenu(kind: string | null | undefined): Promise<MenuItem[]> {
    const about = await afterSelecting(() => api.call('map/selection/about', { view: view.view }))
    const hasOrder = kind === 'Part' || kind === 'Region' || kind === 'Event'
    return [
      ...(hasOrder ? [...orderItems(act, false), '-' as const] : []),
      ...editItems(act, false, shared.clipboard, target),
      '-',
      frameItem(false),
      item('MAP_Actions_Go_To', act.jump, { tip: t('MAP_Actions_Go_To_TT'), shortcut: 'Jump' }),
      ...selectionItems(select, about),
    ]
  }
  function creationMenu(): MenuItem[] {
    const kinds = new Set(info?.creatable.map(({ kind }) => kind))
    const ofKind = (kind: string) => info?.creatable.filter((type) => type.kind === kind) ?? []
    const items = [...kinds].map((kind) => ({
      label: kind,
      items: ofKind(kind).map((type) => ({ label: type.class, onselect: () => create(type) })),
    }))
    return [
      { label: t('MAP_Contents_Create'), items, disabled: !items.length },
      ...pasteItems(act, shared.clipboard, target),
    ]
  }
  // A viewport shows them, too. What is selected there isn't always in one of the lists that have an order
  onMount(() => {
    const id = view.view
    shared.menus[id] = {
      object: () => objectMenu(selection.value?.hasOrder ? 'Part' : undefined),
      empty: creationMenu,
    }
    return () => (shared.menus[id] = undefined)
  })
  function menu(row: ListRow | undefined): MenuItem[] | Promise<MenuItem[]> {
    if (!row) return []
    const [, , what, kind] = row.cells
    if (what === 'map') return mapMenu()
    return what === 'object' ? objectMenu(kind) : groupMenu(row)
  }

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
      <HelpButton title={t('MAP_Contents_Search_Help')} texts={searchHelp()} />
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
    </Header>
    {#each info?.problems ?? [] as problem, at (at)}
      <p {@attach tooltip(problemText(problem))}>{problemText(problem)}</p>
    {/each}
    <Tree
      bind:this={list}
      source="map/contents"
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
      onactivate={(row) => {
        if (row.cells[2] === 'object' || row.cells[2] === 'map') run(shared.frame(api, view.view, [row.id]))
      }}
      typing={false}
    >
      {#snippet empty()}
        {#if answer.value === null}<EmptyState title={t('MAP_Contents_No_Map')} />{/if}
      {/snippet}
    </Tree>
  </div>
{/if}

{#if toMap}<ToMap how={toMap} onclose={() => (toMap = undefined)} />{/if}
{#if dialog === 'matching'}<MatchingDialog onclose={() => (dialog = undefined)} />{/if}
{#if dialog === 'grid'}<GridDialog onclose={() => (dialog = undefined)} />{/if}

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
