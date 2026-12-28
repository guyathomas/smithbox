<!-- The entries of a type as a table (`MsbEntryView.cs`). -->
<script lang="ts">
  import { tick } from 'svelte'
  import { ApiError, resource, type ListRow } from '$lib/api'
  import {
    EmptyState,
    ErrorPanel,
    Icon,
    IconButton,
    t,
    Table,
    TextField,
    tooltip,
    VanillaMark,
    VirtualList,
    type MenuItem,
    type TableSort,
  } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { MapDataChoice } from '../../../../bindings/ed-map/page'
  import { actionsOf } from '../actions'
  import Search from './Search.svelte'
  import { editItems, item, orderItems } from '../menus'
  import { copyText, isOf, run, useMaps, useSettings } from '../shared.svelte'
  import ToMap from '../ToMap.svelte'
  import Columns from './Columns.svelte'

  interface Props {
    choice: MapDataChoice
    /** The object to scroll to when it changes. */
    wanted: number | undefined
  }
  const { choice, wanted }: Props = $props()

  const { api, view, shared } = useMaps()
  const settings = useSettings()
  const of = $derived({ view: view.view, ...choice })

  /** The cells of a row before its fields. */
  const FIXED = 9

  const answer = resource(() => api.call('map/data/info', of), {
    outdated: (event, value) =>
      (isOf(event, api.id, view.view) && event.kind === 'view-changed' && event.change !== 'Selection') ||
      event.kind === 'settings-changed' ||
      (event.kind === 'doc-changed' && event.project === api.id && !!value && event.docs.includes(value.map)),
  })
  const info = $derived(answer.value ?? undefined)

  let search = $state.raw({ text: '', exact: false })
  let onlyIssues = $state(false)
  let onlyChanged = $state(false)
  /** By type, as each has other columns. */
  let sorts = $state.raw<Record<string, TableSort>>({})
  let shares = $state.raw<Record<string, Record<string, number>>>({})
  const type = $derived(`${choice.category}/${choice.name}`)

  const columns = $derived([
    { id: 'index', label: t('MAPDAT_Column_Index'), tip: t('MAPDAT_Column_Index_TT'), share: 0.3 },
    { id: 'name', label: t('MAPDAT_Column_Name'), share: 1.4 },
    { id: 'issues', label: t('MAPDAT_Column_Issues'), tip: t('MAPDAT_Column_Issues_TT'), share: 0.4 },
    { id: 'uses', label: t('MAPDAT_Column_Uses'), tip: t('MAPDAT_Column_Uses_TT'), share: 0.45 },
    ...(info?.columns ?? []).map(({ path, title }) => ({ id: path, label: title, tip: path, share: 1 })),
    { id: 'alias', label: t('MAPDAT_Column_Alias'), share: 1 },
  ])
  const sort = $derived.by(() => {
    const known = sorts[type]
    return known && columns.some(({ id }) => id === known.id) ? known : { id: 'index', descending: false }
  })
  const args = $derived({ ...of, ...search, sort: sort.id, descending: sort.descending, onlyIssues, onlyChanged })

  const highlights = $derived(settings.values.MapEditor_Vanilla_Highlight ?? false)
  $effect(() => {
    if (info && !info.isCompared && (highlights || onlyChanged)) void shared.readVanilla(api, info.map)
  })

  let list = $state<ReturnType<typeof VirtualList>>()

  // One cell is edited at a time, and gets its text when the field is left
  let edited = $state.raw<{ row: number; path: string; text: string }>()
  let input = $state<ReturnType<typeof TextField>>()
  async function edit(row: number, path: string) {
    if (!info?.isObjects) return
    const text = await api.call('map/data/value', { object: row, path })
    if (text === null) {
      throw new ApiError({ code: 'Refused', message: t('MAPDAT_Not_Editable', path), details: null })
    }
    edited = { row, path, text }
    await tick()
    input?.focus()
  }
  async function set(text: string, { row, path }: { row: number; path: string }) {
    const refused = await api.call('map/data/set', { ...of, object: row, path, text })
    if (refused !== null) report(new ApiError({ code: 'Refused', message: refused, details: null }))
  }
  function endEdit(focusList: boolean) {
    if (!edited) return
    edited = undefined
    if (focusList) list?.focus()
  }

  let toMap = $state<'duplicate' | 'move'>()
  const act = actionsOf(
    api,
    () => view.view,
    (how) => (toMap = how),
  )
  function menu(row: ListRow | undefined): MenuItem[] {
    if (!row || !info?.isObjects) return []
    const [, name = '', , , , , , , id] = row.cells
    const isOfMap = ['Part', 'Region', 'Event'].includes(choice.category)
    const isModel = choice.category === 'Model'
    return [
      item('MAPDAT_Copy_Name', () => copyText(name), { tip: t('MAPDAT_Copy_Name_TT') }),
      ...(id ? [item('MAPDAT_Copy_ID', () => copyText(id), { tip: t('MAPDAT_Copy_ID_TT', id) })] : []),
      {
        label: t('MAPDAT_Edit'),
        disabled: !info.columns.length,
        items: info.columns.map(({ path }) => ({ label: path, onselect: () => run(edit(row.id, path)) })),
      },
      ...(isModel
        ? []
        : [
            '-' as const,
            ...(isOfMap ? [...orderItems(act, false), '-' as const] : []),
            ...editItems(act, false, shared.clipboard, { map: info.map, name: undefined }),
          ]),
    ]
  }

  function create() {
    if (!info?.create) return
    const { kind, class: name } = info.create
    const { map } = info
    const create = async () =>
      api.call('map/object/create', { map, kind, class: name, fields: [], at: await shared.placement(api, view.view) })
    run(create())
  }
</script>

{#snippet field(row: ListRow, path: string, text: string)}
  {#if edited?.row === row.id && edited.path === path}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <span
      class="edited"
      onfocusout={() => endEdit(false)}
      onkeydown={(event) => {
        if (event.isComposing || (event.key !== 'Enter' && event.key !== 'Escape')) return
        event.stopPropagation()
        endEdit(true)
      }}
    >
      <TextField bind:this={input} value={edited.text} target={{ row: row.id, path }} oncommit={set} label={path} />
    </span>
  {:else}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <span
      class="kit-cut"
      data-column={path}
      ondblclick={() => run(edit(row.id, path))}
      {@attach tooltip(info?.isObjects ? `${text}\n\n${t('MAPDAT_Edit_TT')}` : text)}
    >
      {text}
    </span>
  {/if}
{/snippet}

{#snippet line(row: ListRow)}
  {const [index, name, alias, severity, count, issues, uses, users] = $derived(row.cells)}
  <div class="kit-table-row cells">
    <span class="muted kit-cut">{index}</span>
    <span
      class="kit-cut"
      {@attach tooltip(t(info?.isObjects === false ? 'MAPDAT_Not_An_Object' : 'MAPDAT_Index', index))}
    >
      <VanillaMark status={row.vanilla}>{name}</VanillaMark>
    </span>
    <span>
      {#if severity}
        <span class={['issues', severity]} role="note" aria-label={issues} {@attach tooltip(issues)}>
          <Icon name="ExclamationTriangle" />{#if Number(count) > 1}<span>{count}</span>{/if}
        </span>
      {/if}
    </span>
    <span
      class={['kit-cut', { muted: uses === '0' }]}
      {@attach tooltip(uses ? (uses === '0' ? t('MAPDAT_Not_Used') : t('MAPDAT_Used_By', users)) : undefined)}
    >
      {uses}
    </span>
    {#each info?.columns ?? [] as { path }, at (path)}{@render field(row, path, row.cells[FIXED + at] ?? '')}{/each}
    <span class="alias kit-cut" {@attach tooltip(alias)}>{alias}</span>
  </div>
{/snippet}

{#if answer.error && !info}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else}
  <Search
    {search}
    label={t('MAPDAT_Search_Entries')}
    onsearch={(text, exact) => (search = { text, exact })}
    onleave={() => list?.focus()}
  >
    <Columns {of} {info} />
    <IconButton
      icon="ExclamationTriangle"
      label={t('MAPDAT_Only_Issues')}
      tip={t('MAPDAT_Only_Issues_TT')}
      pressed={onlyIssues}
      onclick={() => (onlyIssues = !onlyIssues)}
    />
    <IconButton
      icon="Pencil"
      label={t('MAPDAT_Only_Changed')}
      tip={t('MAPDAT_Only_Changed_TT')}
      pressed={onlyChanged}
      onclick={() => (onlyChanged = !onlyChanged)}
    />
    <IconButton
      icon="Crosshairs"
      label={t('MAPDAT_Follow')}
      tip={t('MAPDAT_Follow_TT')}
      pressed={settings.values.MapDataEditor_EntryView_Follow_Selection ?? true}
      onclick={() =>
        settings.set({
          MapDataEditor_EntryView_Follow_Selection: !settings.values.MapDataEditor_EntryView_Follow_Selection,
        })}
    />
    <IconButton
      icon="Plus"
      label={t('MAPDAT_New')}
      tip={info?.create ? t('MAPDAT_New_TT', info.create.class) : undefined}
      disabled={info?.create ? false : t('MAPDAT_New_None_TT')}
      onclick={create}
    />
  </Search>
  <Table
    {columns}
    label={t('MAPDAT_Entries')}
    {sort}
    onsort={(sort) => (sorts = { ...sorts, [type]: sort })}
    bind:shares={() => shares[type] ?? {}, (now) => (shares = { ...shares, [type]: now })}
  >
    <VirtualList
      bind:this={list}
      source="map/data/entries"
      {args}
      label={t('MAPDAT_Entries')}
      row={line}
      active={wanted}
      selectable={info?.isObjects ?? true}
      outdated={(event, docs) => {
        if (event.kind === 'settings-changed' || event.kind === 'locale-changed') return 'list'
        if (event.kind === 'doc-changed' && event.project === api.id)
          return event.docs.some((doc) => docs.includes(doc)) ? 'list' : undefined
        if (!isOf(event, api.id, view.view) || event.kind !== 'view-changed') return undefined
        return event.change === 'Selection' ? 'rows' : 'list'
      }}
      {menu}
    >
      {#snippet empty()}<EmptyState title={t(info?.count ? 'MAPDAT_None_Found' : 'MAPDAT_No_Entries')} />{/snippet}
    </VirtualList>
  </Table>
{/if}

{#if toMap}<ToMap how={toMap} onclose={() => (toMap = undefined)} />{/if}

<style>
  .cells {
    flex: 1;
  }

  .muted {
    color: var(--kit-muted);
  }

  .alias {
    color: var(--ImGui_AliasName_Text);
  }

  .issues {
    display: inline-flex;
    gap: 0.2rem;
  }

  .Error {
    color: var(--ImGui_Warning_Text_Color);
  }

  .edited {
    display: flex;
  }
</style>
