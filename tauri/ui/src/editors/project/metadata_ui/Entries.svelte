<!-- The aliases of a type or the options of an enum, edited where they are. -->
<script lang="ts">
  import { useProject, type ListRow } from '$lib/api'
  import {
    Button,
    EmptyState,
    ErrorPanel,
    Icon,
    IconButton,
    SearchField,
    t,
    Table,
    TextField,
    Toolbar,
    tooltip,
    VirtualList,
    type MenuItem,
  } from '$lib/kit'
  import { keyText, report } from '$lib/shell'
  import type { EntryField, Page, ShownList } from '../../../bindings/ed-project/metadata_ui'
  import { keys } from './texts'

  interface Props {
    page: Page
    list: ShownList
    canEdit: boolean
    /** Where the aliases come from. */
    sources: string | undefined
    duplicate: () => unknown
    remove: () => unknown
    filter: string
    readOnly: boolean
  }

  let {
    page,
    list,
    canEdit,
    sources,
    duplicate,
    remove,
    filter = $bindable(),
    readOnly = $bindable(),
  }: Props = $props()

  const api = useProject()
  const words = $derived(keys[page])
  const view = $derived({ editor: 'project', view: page === 'Aliases' ? 1 : 2 })
  /** With the shares of the C# tables. */
  const columns = $derived(
    page === 'Aliases'
      ? [
          { id: 'Id' as const, label: t('META_Column_Id'), share: 0.2 },
          { id: 'Name' as const, label: t('META_Column_Name'), share: 0.5 },
          { id: 'Tags' as const, label: t('META_Column_Tags'), tip: t('META_Column_Tags_TT'), share: 0.3 },
        ]
      : [
          { id: 'Id' as const, label: t('META_Column_Value'), share: 0.2 },
          { id: 'Name' as const, label: t('META_Column_Name'), share: 0.5 },
          { id: 'Description' as const, label: t('META_Column_Description'), share: 0.8 },
        ],
  )

  let rows = $state<ReturnType<typeof VirtualList>>()
  let box: HTMLDivElement

  const run = (work: unknown) => void Promise.resolve(work).catch(report)

  interface Target {
    list: number
    id: number
    field: EntryField
  }
  /** An edit that came while the user was typing in a field here. */
  let waits = false
  const isTyping = () => document.activeElement instanceof HTMLInputElement && box.contains(document.activeElement)
  /** An entry that no longer matches the search stays while the user is in its fields: they would go with it. */
  function left({ relatedTarget }: FocusEvent) {
    // The field keeps the focus when the user goes to another program
    if (!waits || isTyping() || (relatedTarget instanceof HTMLInputElement && box.contains(relatedTarget))) return
    waits = false
    rows?.refresh()
  }

  const edit = (text: string, target: Target) => api.call('project/edit-entry', { ...target, text })

  async function add() {
    // The new one may not match, and it's what the user wants to see
    filter = ''
    await api.call('project/add-entry', list.list)
  }

  /** To the keyboard's row: its name is what is edited most. */
  const enter = (row: ListRow) =>
    box.querySelector<HTMLInputElement>(`[data-id="${row.id}"] [data-field="Name"] input`)?.focus()

  interface Dragged {
    entries: number
    id: number
  }
  const isEntry = (data: unknown): data is Dragged => (data as Partial<Dragged> | null)?.entries === list.list

  function move(data: unknown, target: ListRow | undefined, after: boolean) {
    if (!isEntry(data) || !target) return
    run(api.call('project/move-entries', { list: list.list, filter, id: data.id, target: target.id, after }))
  }

  const menu = (row: ListRow | undefined): MenuItem[] =>
    row && canEdit
      ? [
          {
            label: t('META_AliasMenu_Context_Duplicate'),
            icon: 'Clone',
            shortcut: keyText('Duplicate'),
            onselect: () => run(duplicate()),
          },
          {
            label: t('META_AliasMenu_Context_Delete'),
            icon: 'Trash',
            shortcut: keyText('Delete'),
            onselect: () => run(remove()),
          },
        ]
      : []

  /** An option can have names in other languages only. */
  const hint = (row: ListRow, field: EntryField) =>
    field === 'Name' && row.cells[3] ? t('META_EnumMenu_Missing_Language_Entry', row.cells[3]) : undefined
</script>

<Toolbar label={list.name}>
  <div class="search">
    <SearchField
      value={filter}
      label={t(words.filter)}
      placeholder={t(words.filter)}
      onfilter={(text) => void (filter = text)}
      onleave={() => rows?.focus()}
    />
  </div>
  <IconButton icon="Plus" label={t(words.add)} disabled={!canEdit} onclick={() => run(add())} />
  <IconButton
    icon="Sort"
    label={t(words.sort)}
    disabled={!canEdit}
    onclick={() => run(api.call('project/sort-entries', list.list))}
  />
  <Button
    icon={readOnly ? 'Lock' : 'Unlock'}
    aria-label={t(words.readOnlyOn)}
    aria-pressed={readOnly}
    tip={t(words.readOnly, t(readOnly ? words.readOnlyOn : words.readOnlyOff))}
    onclick={() => (readOnly = !readOnly)}
  />
  <div class="about">
    <span role="status">{t(words.count, list.count)}</span>
    {#if sources}
      <span class="sources kit-cut" {@attach tooltip(`${sources}\n\n${t('META_AliasMenu_Sources_TT')}`)}>
        {sources}
      </span>
    {/if}
  </div>
</Toolbar>
{#if list.protected}<ErrorPanel error={list.protected} compact />{/if}
<div class="entries" bind:this={box} onfocusout={left}>
  <Table {columns} label={list.name}>
    <VirtualList
      bind:this={rows}
      source="project/entries"
      args={{ list: list.list, filter }}
      label={list.name}
      rowHeight={1.9}
      active={list.active ?? undefined}
      {menu}
      onactivate={enter}
      drag={canEdit
        ? (row) => ({ data: { entries: list.list, id: row.id }, label: t(words.move, row.cells[0]) })
        : undefined}
      over={(data, row, where) => isEntry(data) && !!row && where !== 'into'}
      ondrop={(data, row, where) => move(data, row, where === 'after')}
      outdated={(event, docs) => {
        // The texts of an enum are in the language of the settings
        if (event.kind === 'settings-changed') return 'rows'
        if (!('project' in event) || event.project !== api.id) return undefined
        if (event.kind === 'doc-changed') {
          if (!event.docs.some((doc) => docs.includes(doc))) return undefined
          if (event.cause.kind !== 'Edit' || !isTyping()) return 'list'
          waits = true
          return 'rows'
        }
        return event.kind === 'view-changed' && event.editor === view.editor && event.view === view.view
          ? 'rows'
          : undefined
      }}
    >
      {#snippet row(row)}
        <div class="kit-table-row line">
          {#each columns as { id: field, label }, at (field)}
            {const text = $derived(row.cells[at] ?? '')}
            <div class="cell" data-field={field} {@attach tooltip(field === 'Description' ? text : undefined)}>
              {#if at === 0 && canEdit}<span class="handle"><Icon name="Bars" /></span>{/if}
              {#if canEdit}
                <TextField
                  value={text}
                  target={{ list: list.list, id: row.id, field }}
                  oncommit={edit}
                  label="{label}: {row.cells[0]}"
                  placeholder={hint(row, field)}
                />
              {:else if text}
                <span class="kit-cut kit-selectable">{text}</span>
              {:else}
                <span class="kit-cut missing">{hint(row, field)}</span>
              {/if}
            </div>
          {/each}
        </div>
      {/snippet}
      {#snippet empty()}
        {#if list.count}
          <EmptyState title={t('KIT_No_Matches')} />
        {:else}
          <EmptyState title={list.name}>
            <Button icon="Plus" disabled={!canEdit} onclick={() => run(add())}>{t(words.addFirst)}</Button>
          </EmptyState>
        {/if}
      {/snippet}
    </VirtualList>
  </Table>
</div>

<style>
  .search {
    display: flex;
    flex: 1 0 9rem;
  }

  .about {
    display: flex;
    min-width: 0;
    align-items: center;
    gap: 0.8rem;
    height: var(--kit-control);
    padding: 0 0.4rem;
    white-space: nowrap;
  }

  .sources {
    color: var(--kit-muted);
  }

  .entries {
    display: flex;
    flex: 1;
    min-width: 0;
    min-height: 0;
  }

  /* The list scrolls, not the table around it. Its bar is always there, in line with the titles */
  .entries :global(.body) {
    display: flex;
    overflow: hidden;
  }

  .entries :global(.kit-list) {
    overflow-x: hidden;
    overflow-y: scroll;
  }

  /* As wide as the titles: the list leaves some room at both sides */
  .line {
    flex: 1;
    min-width: 0;
    margin: 0 -0.4rem;
  }

  .cell {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  .handle {
    flex: none;
    color: var(--kit-muted);
  }

  .missing {
    color: var(--kit-muted);
  }
</style>
