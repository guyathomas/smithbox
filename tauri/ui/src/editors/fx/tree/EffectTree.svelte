<!-- The states, nodes, configs and actions of the effect (`FxEffectTree.cs`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource, type ListRow } from '$lib/api'
  import {
    afterSelecting,
    EmptyState,
    ErrorPanel,
    Icon,
    IconButton,
    isDialogOpen,
    Menu,
    Progress,
    SearchField,
    Select,
    t,
    tooltip,
    Tree,
    type MenuItem,
  } from '$lib/kit'
  import { defineMenus, defineShortcuts, Job, report } from '$lib/shell'
  import type { FxTreeEdit } from '../../../bindings/ed-fx/edits'
  import type { FxTreeItem } from '../../../bindings/ed-fx/ui_tree'
  import { item } from '../ui/menus'
  import { run, useEffects, useSettings } from '../ui/shared.svelte'
  import { usePlayback } from '../viewport/playback.svelte'
  import DeleteState from './DeleteState.svelte'
  import Extract from './Extract.svelte'
  import Inline from './Inline.svelte'
  import { actionItems, slotItems, treeCog, treeMenu, type Loaded, type TreeActions } from './menus'
  import Note from './Note.svelte'
  import SaveTemplate from './SaveTemplate.svelte'

  const effects = useEffects()
  const player = usePlayback()
  const frame = () => void player.active?.send({ kind: 'frame', selected: true })
  const { api, view, shared, scan } = effects
  const settings = useSettings()
  const at = { view: view.view }
  let list = $state<ReturnType<typeof Tree>>()
  let search = $state.raw({ text: '', exact: false })
  const starters = new Job()

  const answer = resource(() => api.call('fx/tree/info', at), { outdated: effects.isChange })
  const info = $derived(answer.value ?? undefined)
  const shown = $derived(effects.info.value?.shown ?? undefined)
  const nodes = $derived(info && !info.isOlder ? false : t('FX_EffectTree_No_Effect'))
  $effect(() => view.describe(shown?.name ?? ''))
  $effect(() => {
    // Also a part that was selected elsewhere
    const row = info?.row ?? undefined
    if (row !== undefined && list) untrack(() => run(list!.reveal(row)))
  })

  // ---- What is done with a part

  type Asked = { kind: 'template' | 'note' | 'delete-state' | 'inline' | 'extract'; item: FxTreeItem; doc: number }
  let asked = $state.raw<Asked>()
  const onclose = () => (asked = undefined)
  const ask = (kind: Asked['kind']) => (item: FxTreeItem) => {
    if (info) asked = { kind, item, doc: info.doc }
  }

  async function look() {
    const [clipboard, templates] = await Promise.all([api.call('fx/tree/clipboard'), api.call('fx/templates/list')])
    Object.assign(shared, { clipboard, templates })
  }
  run(look())

  async function change(edit: FxTreeEdit) {
    if (!info) return
    const { select } = await api.call('fx/tree/edit', { ...at, doc: info.doc, edit })
    if (select !== null) await api.call('fx/view/select-item', { ...at, item: select })
  }
  const copy = async (item: number) => {
    if (!info) return
    await api.call('fx/tree/copy', { doc: info.doc, item })
    await look()
  }
  const show: TreeActions['show'] = (node, how) => run(api.call('fx/tree/show', { ...at, node, how }))
  const actions: TreeActions = {
    frame,
    edit: (edit) => run(change(edit)),
    copy: (item) => run(copy(item)),
    cut: (item) => run(copy(item).then(() => change({ kind: 'delete', item }))),
    show,
    preview: (state) => run(api.call('fx/view/preview-state', { ...at, state })),
    deleteState: ask('delete-state'),
    saveTemplate: ask('template'),
    removeTemplate: (name) => run(api.call('fx/templates/remove', { name }).then(look)),
    buildStarters: () =>
      void starters
        .run((options) => api.startTask('fx/templates/build-starters', undefined, options))
        .then((error) => (error ? report(error) : look())),
    editNote: ask('note'),
    openEffect: effects.go,
    inline: ask('inline'),
    extract: ask('extract'),
  }

  /** Nothing for a row that has gone since the list was read, as when another effect is opened. */
  const partOf = (row: ListRow) => {
    const text = row.cells[5]
    return text === undefined ? undefined : (JSON.parse(text) as FxTreeItem)
  }

  /** What the menu shows once it is known. */
  function load(part: FxTreeItem): Loaded {
    const wait = (): MenuItem[] => [{ heading: t('KIT_Loading') }]
    const { clipboard, templates } = shared
    const loaded = $state<Loaded>({ clipboard, templates, slots: wait(), choices: wait() })
    if (!info || part.item === null) return loaded
    const id = part.item
    const fill = (items: MenuItem[], now: MenuItem[]) => void items.splice(0, items.length, ...now)
    if (part.kind === 'Config') {
      const { doc } = info
      const slots = async (isScanned: boolean) =>
        fill(loaded.slots, slotItems(id, await api.call('fx/tree/slots', { doc, item: id }), isScanned, actions))
      run(
        slots(effects.info.value?.isScanned ?? false).then(async () => {
          if (effects.info.value?.isScanned) return
          await scan()
          await slots(true)
        }),
      )
    }
    if (part.kind === 'State' && info.isOlder)
      run(
        scan().then(async () =>
          fill(loaded.choices, actionItems(id, await api.call('fx/tree/action-choices'), actions)),
        ),
      )
    return loaded
  }
  function menu(row: ListRow | undefined): MenuItem[] {
    const part = row && partOf(row)
    if (!part || !info) return []
    return treeMenu(part, info, actions, load(part))
  }

  // ---- Keys

  /** The selected part, once a click or a key before this one has arrived. */
  const onSelected = (act: (part: FxTreeItem, isOlder: boolean) => unknown) => () => {
    if (isDialogOpen()) return false
    run(
      afterSelecting(async () => {
        const now = await api.call('fx/tree/info', at)
        if (now?.selected) await act(now.selected, now.isOlder)
      }),
    )
  }
  const isPart = ({ kind }: FxTreeItem) => kind === 'Action' || kind === 'Call'
  function duplicate(part: FxTreeItem, isOlder: boolean) {
    const can = part.kind === 'Node' ? part.isEditable : isPart(part) ? isOlder && !part.isFixed : true
    if (can) return change({ kind: 'duplicate', item: part.item! })
  }
  function remove(part: FxTreeItem, isOlder: boolean) {
    if (part.kind === 'State') {
      if (part.count > 1) actions.deleteState(part)
      return
    }
    const isLast = (part.kind === 'Config' || part.kind === 'Call') && part.count < 2
    const can = part.kind === 'Node' ? part.isEditable : isPart(part) ? isOlder && !part.isFixed : true
    if (can && !isLast) return change({ kind: 'delete', item: part.item! })
  }
  async function paste(part: FxTreeItem, isOlder: boolean) {
    const id = part.item!
    const clipboard = await api.call('fx/tree/clipboard')
    if (!isOlder && part.kind === 'Action') {
      if (clipboard.action) return change({ kind: 'pasteOver', action: id })
    } else if (!clipboard.item) {
      return
    } else if (part.kind === 'Node' && !isOlder) {
      return change(part.isEditable ? { kind: 'pasteAfter', item: id } : { kind: 'pasteChild', node: id })
    } else if (isOlder && (part.kind === 'State' || isPart(part))) {
      if (clipboard.isStateAction !== (part.kind === 'Call') && !part.isFixed)
        return change({ kind: 'pasteAfter', item: id })
    }
  }
  const move = (step: number) => (part: FxTreeItem, isOlder: boolean) => {
    const canMove =
      part.kind === 'State' ||
      (part.kind === 'Node' && part.isEditable) ||
      (part.kind === 'Exit' && !isOlder) ||
      (isPart(part) && isOlder && !part.isFixed)
    const to = part.index + step
    if (canMove && to >= 0 && to < part.count) return change({ kind: 'move', item: part.item!, step })
  }
  const context = 'fx/tree'
  defineShortcuts([
    { id: 'Frame', context, run: onSelected(frame) },
    {
      id: 'Copy',
      context,
      run: onSelected((part) => (isPart(part) || (part.kind === 'Node' && part.isEditable) ? copy(part.item!) : null)),
    },
    { id: 'Paste', context, run: onSelected(paste) },
    { id: 'Duplicate', context, run: onSelected(duplicate) },
    { id: 'Delete', context, run: onSelected(remove) },
    { id: 'Reorder_Up', context, repeat: true, run: onSelected(move(-1)) },
    { id: 'Reorder_Down', context, repeat: true, run: onSelected(move(1)) },
  ])
  const hasNode = $derived(info?.selected?.kind === 'Node' && info.selected.isEditable)
  defineMenus({
    editor: 'fx',
    edit: () => [
      item(t('FX_EffectTree_Duplicate'), onSelected(duplicate), {
        tip: t('FX_EffectTree_Duplicate_TT'),
        shortcut: 'Duplicate',
        disabled: !hasNode,
      }),
      item(t('FX_EffectTree_Delete'), onSelected(remove), {
        tip: t('FX_EffectTree_Delete_TT'),
        shortcut: 'Delete',
        disabled: !hasNode,
      }),
    ],
  })

  // ---- Dragging a node onto another makes it the last child of that

  // Item numbers start again in each effect. Keep a drag with its tree and document.
  const dragOwner = Symbol()
  interface Dragged {
    owner: symbol
    doc: number
    node: number
  }
  const drag = (row: ListRow) => {
    const part = partOf(row)
    if (!info || part?.kind !== 'Node' || !part.isEditable || part.item === null) return undefined
    const data: Dragged = { owner: dragOwner, doc: info.doc, node: part.item }
    return { data, label: t('FX_EffectTree_Drag', part.name) }
  }
  function reparent(data: unknown, row: ListRow | undefined): FxTreeEdit | undefined {
    const from = data as Partial<Dragged> | null
    if (!info || from?.owner !== dragOwner || from.doc !== info.doc || from.node === undefined) return
    if (!row || row.heading) return
    const part = partOf(row)
    if (part?.kind !== 'Node' || part.item === null || part.item === from.node) return
    return { kind: 'reparent', node: from.node, parent: part.item }
  }
  const over = (data: unknown, row: ListRow | undefined, where: string) => where === 'into' && !!reparent(data, row)
  const drop = (data: unknown, row: ListRow | undefined) => {
    const edit = reparent(data, row)
    if (edit) actions.edit(edit)
  }
</script>

{#snippet line(row: ListRow)}
  {const [label = '', dimmed, found, problems, note] = $derived(row.cells)}
  {const part = $derived(partOf(row))}
  {#if part?.kind === 'Node' && !info?.isOlder}
    <IconButton
      plain
      icon={part.isHidden ? 'EyeSlash' : 'Eye'}
      label={t(part.isHidden ? 'FX_EffectTree_Show' : 'FX_EffectTree_Hide')}
      tip={t('FX_EffectTree_Visibility_TT')}
      onclick={(event) => show(part.item, event.altKey ? 'Solo' : part.isHidden ? 'Show' : 'Hide')}
    />
  {/if}
  {#if problems}
    <span class="problem" role="note" aria-label={problems} {@attach tooltip(problems)}>
      <Icon name="ExclamationTriangle" />
    </span>
  {/if}
  <span class={['label', part?.kind, { dimmed, found }]} {@attach tooltip(note || undefined)}>{label}</span>
{/snippet}

{#if answer.error && !info}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else}
  <div class="panel">
    <div class="top">
      <Menu icon="Cogs" label={t('FX_List_Options')} items={() => treeCog(settings, (how) => show(null, how), nodes)} />
      <div class="search">
        <SearchField
          value={search.text}
          exact={search.exact}
          onfilter={(text, exact) => (search = { text, exact })}
          onleave={() => list?.focus()}
          label={t('FX_EffectTree_Header')}
        />
      </div>
      <IconButton
        icon="Eye"
        label={t('FX_Cog_Show_All_Nodes')}
        tip={t('FX_EffectTree_Show_All_TT')}
        disabled={nodes}
        onclick={() => show(null, 'Show')}
      />
      <IconButton
        icon="EyeSlash"
        label={t('FX_Cog_Hide_All_Nodes')}
        tip={t('FX_EffectTree_Hide_All_TT')}
        disabled={nodes}
        onclick={() => show(null, 'Hide')}
      />
    </div>
    {#if shown && shown.versions.length > 1}
      <div class="pick">
        <Select
          value={String(shown.doc)}
          options={shown.versions.map((version, index) => ({
            value: String(version.doc),
            label: t('FX_EffectTree_Version', index + 1, shown.versions.length, version.label),
          }))}
          onselect={(doc) => run(api.call('fx/view/select-version', { ...at, doc: Number(doc) }))}
          label={t('FX_Window_Effect_List')}
          tip={t('FX_EffectTree_Version_TT')}
        />
      </div>
    {/if}
    {#if info && info.variants > 1}
      <div class="pick">
        <Select
          value={String(info.variant)}
          options={Array.from({ length: info.variants }, (_, index) => ({
            value: String(index),
            label: t('FX_EffectTree_Variant', index + 1, info.variants),
          }))}
          onselect={(variant) => run(api.call('fx/view/select-variant', { ...at, variant: Number(variant) }))}
          label={t('FX_EffectTree_Header')}
          tip={t('FX_EffectTree_Variant_TT')}
        />
      </div>
    {/if}
    {#if starters.running}
      <Progress
        value={starters.info?.progress ?? null}
        label={t('FX_EffectTree_Build_Starters')}
        message={starters.info?.message}
        oncancel={() => starters.cancel()}
      />
    {/if}
    {#if shown?.error}
      <ErrorPanel error={shown.error} />
    {:else if info}
      <Tree
        bind:this={list}
        source="fx/tree"
        args={{ ...at, ...search }}
        label={t('FX_EffectTree_Header')}
        row={line}
        outdated={(event) => effects.outdated(event)}
        ontoggle={(row, open) => run(api.call('fx/tree/fold', { ...at, row: row.id, open }))}
        {menu}
        {drag}
        {over}
        ondrop={drop}
      >
        {#snippet empty()}<EmptyState title={t('FX_EffectTree_No_Matches')} />{/snippet}
      </Tree>
    {:else if answer.value === null}
      <EmptyState title={t('FX_EffectTree_No_Effect')} />
    {/if}
  </div>
{/if}

{#if asked?.kind === 'template'}
  <SaveTemplate {...asked} onsaved={look} {onclose} />
{:else if asked?.kind === 'note'}
  <Note {...asked} {onclose} />
{:else if asked?.kind === 'delete-state'}
  <DeleteState {...asked} isOlder={info?.isOlder ?? false} onapply={change} {onclose} />
{:else if asked?.kind === 'inline'}
  <Inline {...asked} onapply={change} {onclose} />
{:else if asked?.kind === 'extract'}
  <Extract {...asked} onapply={change} {onclose} />
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .top {
    display: flex;
    flex: none;
    align-items: flex-start;
    gap: 0.3rem;
    padding: 0.3rem;
  }

  .search {
    flex: 1 1 6rem;
    min-width: 0;
  }

  .pick {
    display: flex;
    flex: none;
    padding: 0 0.3rem 0.3rem;
  }

  .label {
    flex: none;
    margin-right: 0.5rem;
    white-space: nowrap;
  }

  .Exit,
  .Call,
  .dimmed {
    color: var(--kit-muted);
  }

  .found {
    font-weight: 600;
  }

  .problem {
    display: flex;
    flex: none;
    color: var(--kit-warning);
  }
</style>
