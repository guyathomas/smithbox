<!-- Every effect of the project, with a search and filters, and what is done with whole effects (`FxEffectList.cs`). -->
<script lang="ts">
  import { tick } from 'svelte'
  import { platform, resource, type ListRow } from '$lib/api'
  import {
    afterSelecting,
    Alias,
    aliasMode,
    confirm,
    EmptyState,
    ErrorPanel,
    Icon,
    IconButton,
    Menu,
    Progress,
    SearchField,
    Select,
    t,
    TextField,
    tooltip,
    VanillaMark,
    VirtualList,
    type MenuItem,
  } from '$lib/kit'
  import { mergeFromFile } from '$lib/merge/from-file'
  import { defineMenus, defineShortcuts, report } from '$lib/shell'
  import type { FxListFilter, FxRow } from '../../../bindings/ed-fx/ui_list'
  import AliasDialog from './AliasDialog.svelte'
  import Binders from './Binders.svelte'
  import ChangeId from './ChangeId.svelte'
  import Compare from './Compare.svelte'
  import CompareWith from './CompareWith.svelte'
  import Delete from './Delete.svelte'
  import type { Asked } from './dialogs'
  import Duplicate from './Duplicate.svelte'
  import Import from './Import.svelte'
  import { checkState, effectMenu, failedUses, fileMenu, listCog, usesOf, type EffectActions } from './menus'
  import ProjectCheck from './ProjectCheck.svelte'
  import { copyText, run, useEffects, useSettings } from './shared.svelte'

  const effects = useEffects()
  const { api, view, shared, scan } = effects
  const settings = useSettings()
  const info = $derived(effects.info.value)
  const extension = $derived(info?.extension ?? '')
  const listed = $derived(shared.listOf(view.view))
  const change = (to: Parameters<typeof shared.change>[1]) => shared.change(view.view, to)
  let list = $state<ReturnType<typeof VirtualList>>()
  let asked = $state.raw<Asked>()
  const onclose = () => (asked = undefined)

  // ---- Filters

  const filters = resource(() => (info ? api.call('fx/list/filters') : Promise.resolve([])))
  function choose(filter: FxListFilter) {
    change({ filter })
    if (filter === 'UsesResource') scan()
    if (filter === 'Problems' && !shared.check.running)
      run(api.call('fx/check/result').then((result) => void (result || check())))
  }
  const isGrouped = $derived(settings.values.FxEditor_EffectList_Group_By_Binder ?? false)
  /** A search opens all binders once. */
  const search = (text: string, exact: boolean) =>
    change({ text, exact, ...(isGrouped && text && text !== listed.text ? { openAll: true, toggled: [] } : {}) })
  // These have no event of their own
  const rounds = $derived(shared.lookups.round + shared.check.round)
  let seen = shared.lookups.round + shared.check.round
  $effect(() => {
    if (rounds === seen) return
    seen = rounds
    list?.refresh()
  })

  const toggle = (heading: number) =>
    change({
      toggled: listed.toggled.includes(heading)
        ? listed.toggled.filter((other) => other !== heading)
        : [...listed.toggled, heading],
    })

  /** Shows where the effect is, without what would hide it. */
  async function follow(jump: number, row: number, heading: number | null) {
    shared.followed.set(view.view, jump)
    if (!(await api.call('fx/list/shows', { view: view.view, ...listed })))
      change({ text: '', exact: false, filter: 'All' })
    if (heading !== null && listed.openAll === listed.toggled.includes(heading)) toggle(heading)
    await tick()
    await list?.reveal(row)
  }
  $effect(() => {
    if (!info || !list || info.row === null || info.jumps === (shared.followed.get(view.view) ?? 0)) return
    run(follow(info.jumps, info.row, info.heading))
  })

  // ---- What is done with effects

  /** With what is selected once a click or a key before this one has arrived. */
  const onSelected = (act: (effects: FxRow[], shown: FxRow | undefined) => unknown) => () =>
    run(
      afterSelecting(async () => {
        const { picked, shown } = await api.call('fx/view/info', { view: view.view })
        if (picked.length)
          await act(
            picked,
            picked.find(({ id }) => id === shown?.id),
          )
      }),
    )
  const at = { view: view.view }
  const pathsOf = async (docs: number[]) =>
    Object.fromEntries((await api.call('fx/effects/in-binders', { docs })).map(({ path, count }) => [path, count]))

  async function duplicate(effect: FxRow) {
    const [id, ticks] = await Promise.all([
      api.call('fx/effects/free-id', { id: effect.id + 1 }),
      pathsOf([effect.doc]),
    ])
    asked = { kind: 'duplicate', effect, id, binders: Object.keys(ticks) }
  }
  function remove(chosen: FxRow[]) {
    scan()
    asked = { kind: 'delete', effects: chosen }
  }
  async function reload({ doc, name }: FxRow) {
    const isSure = await confirm({
      title: t('FX_EffectList_Reload'),
      text: `${name}\n\n${t('FX_EffectList_Reload_TT')}`,
      accept: t('FX_EffectList_Reload'),
      danger: true,
    })
    if (isSure) await api.call('fx/effects/reload', { doc })
  }
  async function exportFiles(chosen: FxRow[]) {
    const [first] = chosen
    if (!first) return
    const isFolder = chosen.length > 1
    const title = t(`FX_EffectList_Export${isFolder ? '_Many' : ''}`, extension)
    const kind = extension.slice(1)
    const path = isFolder
      ? await platform.pickFolder({ title })
      : await platform.pickSavePath({
          title,
          fileName: `${first.name}${extension}`,
          filters: [{ name: kind.toUpperCase(), extensions: [kind] }],
        })
    if (!path) return
    const docs = chosen.map(({ doc }) => doc)
    const error = await shared.files.run((options) =>
      api.startTask('fx/effects/export', { ...at, docs, path, isFolder }, options),
    )
    if (error) report(error)
  }
  async function importFile() {
    const kind = extension.slice(1)
    const filters = [{ name: kind.toUpperCase(), extensions: [kind] }]
    const path = await platform.pickFile({ title: t('FX_EffectList_Import', extension), filters })
    if (path) asked = { kind: 'import', path, info: await api.startTask('fx/import/read', { ...at, path }).done }
  }
  function check() {
    void shared.check.run((options) => api.startTask('fx/check/run', undefined, options))
  }
  function checkProject() {
    check()
    asked = { kind: 'check' }
  }

  const actionsOf = (chosen: FxRow[]): EffectActions => {
    const docs = chosen.map(({ doc }) => doc)
    const first = chosen[0]!
    const side = (effect: FxRow) => ({ doc: effect.doc, isVanilla: false, name: effect.name })
    return {
      copyIds: () => copyText(chosen.map(({ id }) => id).join('\n')),
      reload: () => run(reload(first)),
      duplicate: () => run(duplicate(first)),
      binders: () => run(pathsOf(docs).then((ticks) => (asked = { kind: 'binders', effects: chosen, ticks }))),
      remove: () => remove(chosen),
      changeId: () =>
        run(
          api.call('fx/effects/free-id', { id: first.id + 1 }).then((id) => {
            scan()
            asked = { kind: 'change-id', effect: first, id }
          }),
        ),
      revert: () => run(api.call('fx/effects/revert', { ...at, docs })),
      compareVanilla: () => {
        const b = { doc: first.doc, isVanilla: true, name: t('FX_EffectList_Compare_Vanilla_Label') }
        asked = { kind: 'compare', a: side(first), b }
      },
      comparePair: () => (asked = { kind: 'compare', a: side(first), b: side(chosen[1]!) }),
      compareWith: () => (asked = { kind: 'compare-with', effect: first }),
      favorite: (isFavorite) => run(api.call('fx/favorites/set', { ids: chosen.map(({ id }) => id), isFavorite })),
      alias: () => (asked = { kind: 'alias', effect: first }),
      exportFiles: () => run(exportFiles(chosen)),
    }
  }

  function menu(row: ListRow | undefined): MenuItem[] {
    if (!row?.cells.length || row.heading) return []
    const effect = JSON.parse(row.cells[6]!) as FxRow
    const isPicked = info?.picked.some(({ doc }) => doc === effect.doc)
    const chosen = isPicked && info ? info.picked : [effect]
    const wait = { heading: t('KIT_Loading') }
    const uses = $state<{ usedBy: MenuItem[]; starts: MenuItem[] }>({ usedBy: [wait], starts: [wait] })
    if (chosen.length === 1)
      void usesOf(api, effect, effects.go, { running: shared.lookups.running, start: scan })
        .catch(failedUses)
        .then(({ usedBy, starts }) => {
          uses.usedBy.splice(0, 1, ...usedBy)
          uses.starts.splice(0, 1, ...starts)
        })
    return effectMenu(chosen, extension, actionsOf(chosen), uses)
  }

  const context = 'fx/effects'
  defineShortcuts([
    { id: 'Duplicate', context, run: onSelected((_, shown) => shown && duplicate(shown)) },
    { id: 'Delete', context, run: onSelected((chosen) => remove(chosen)) },
  ])
  const shownRow = $derived(info?.picked.find(({ id }) => id === info.shown?.id))
  defineMenus({
    editor: 'fx',
    file: () => [
      mergeFromFile(api, view, 'fx', 'FxEditor', 'FX_Merge_From_File_Action', ['fxr', 'ffx', 'ffxbnd', 'dcx']),
      ...fileMenu(settings, shownRow, () => shownRow && run(reload(shownRow))),
    ],
  })
  const aliasStyle = $derived(aliasMode(settings.values.FxEditor_EffectList_Truncate_Aliases))
</script>

{#snippet line(row: ListRow)}
  {const [name = '', alias = '', isUnsaved, star, count, tip = ''] = $derived(row.cells)}
  {#if row.heading}
    <span class="kit-cut" {@attach tooltip(row.cells[4])}>{name}{isUnsaved && '*'} ({star})</span>
  {:else}
    <span class="name" {@attach tooltip(tip)}>
      {#if star}<Icon name="Star" />{/if}
      <VanillaMark status={row.vanilla} enabled>{name}{isUnsaved && '*'}</VanillaMark>
      {#if count}<span class="muted">[{t('FX_EffectList_Binder_Count', count)}]</span>{/if}
    </span>
    <Alias text={alias} mode={aliasStyle} />
  {/if}
{/snippet}

{#if effects.info.error && !info}
  <ErrorPanel error={effects.info.error} onretry={effects.info.refresh} />
{:else if info}
  <div class="panel">
    <div class="top">
      <Menu
        icon="Cogs"
        label={t('FX_List_Options')}
        items={() =>
          listCog(settings, { importFile: () => run(importFile()), check: checkProject }, extension, info.isOlder)}
      />
      <div class="search">
        <SearchField
          value={listed.text}
          exact={listed.exact}
          onfilter={search}
          onleave={() => list?.focus()}
          label={t('FX_List_Search')}
        />
      </div>
      <IconButton
        icon="Download"
        label={t('FX_EffectList_Import', extension)}
        tip={t('FX_EffectList_Import_TT', extension)}
        disabled={!info.isIndexed}
        onclick={() => run(importFile())}
      />
      <IconButton
        icon="CheckSquare"
        label={t('FX_EffectList_Project_Check')}
        {...checkState(info.isOlder)}
        onclick={checkProject}
      />
    </div>
    <div class="filters">
      <Select
        value={listed.filter}
        options={(filters.value ?? [listed.filter]).map((value) => ({
          value,
          label: t(`FX_EffectList_Filter_${value}`),
        }))}
        onselect={(filter) => choose(filter as FxListFilter)}
        label={t('FX_EffectList_Filter_TT')}
        tip={t(`FX_EffectList_Filter_${listed.filter}_TT`)}
      />
      {#if listed.filter === 'UsesResource'}
        <TextField
          value={listed.resource}
          label={t('FX_EffectList_Filter_UsesResource')}
          placeholder={t('FX_EffectList_Resource_Hint')}
          oncommit={(resource) => change({ resource })}
          {@attach tooltip(t('FX_EffectList_Resource_TT'))}
        />
      {/if}
    </div>
    {#if shared.lookups.running && listed.filter === 'UsesResource'}
      <Progress
        value={shared.lookups.info?.progress ?? null}
        label={t('FX_List_Scanning')}
        message={shared.lookups.info?.message}
        oncancel={() => shared.lookups.cancel()}
      />
    {/if}
    {#if shared.files.running}
      <Progress
        value={shared.files.info?.progress ?? null}
        label={t('FX_EffectList_Export', extension)}
        message={shared.files.info?.message}
        oncancel={() => shared.files.cancel()}
      />
    {/if}
    {#if info.error}
      <ErrorPanel error={info.error} />
    {:else if !info.isIndexed}
      {#if shared.indexing.error}
        <ErrorPanel error={shared.indexing.error} onretry={effects.info.refresh} />
      {:else}
        <Progress
          value={shared.indexing.info?.progress ?? null}
          label={t('FX_EffectList_Indexing')}
          message={shared.indexing.info?.message}
        />
      {/if}
    {:else if !info.count}
      <EmptyState title={t('FX_EffectList_Empty')} />
    {:else}
      <VirtualList
        wrap={aliasStyle === 'wrap'}
        bind:this={list}
        source="fx/effects"
        args={{ view: view.view, ...listed }}
        label={t('FX_EffectList_Header')}
        row={line}
        active={info.row ?? undefined}
        outdated={effects.outdated}
        ontoggle={(row) => toggle(row.id)}
        {menu}
      >
        {#snippet empty()}<EmptyState title={t('KIT_No_Matches')} />{/snippet}
      </VirtualList>
    {/if}
  </div>
{/if}

{#if asked?.kind === 'duplicate'}
  <Duplicate {effects} {asked} {onclose} />
{:else if asked?.kind === 'binders'}
  <Binders {effects} {asked} {onclose} />
{:else if asked?.kind === 'delete'}
  <Delete {effects} {asked} {onclose} />
{:else if asked?.kind === 'change-id'}
  <ChangeId {effects} {asked} {onclose} />
{:else if asked?.kind === 'alias'}
  <AliasDialog {effects} {asked} {onclose} />
{:else if asked?.kind === 'import'}
  <Import {effects} {asked} {extension} {onclose} />
{:else if asked?.kind === 'compare'}
  <Compare {effects} {asked} {onclose} />
{:else if asked?.kind === 'compare-with'}
  {const effect = $derived(asked.effect)}
  <CompareWith
    {asked}
    oncompare={(b) => (asked = { kind: 'compare', a: { doc: effect.doc, isVanilla: false, name: effect.name }, b })}
    {onclose}
  />
{:else if asked?.kind === 'check'}
  <ProjectCheck {effects} {onclose} />
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .top,
  .filters {
    display: flex;
    flex: none;
    align-items: flex-start;
    gap: 0.3rem;
    padding: 0.3rem;
  }

  .filters {
    padding-top: 0;
  }

  .search {
    flex: 1 1 6rem;
    min-width: 0;
  }

  .name {
    flex: none;
  }

  .muted {
    margin-left: 0.4rem;
    color: var(--kit-muted);
  }
</style>
