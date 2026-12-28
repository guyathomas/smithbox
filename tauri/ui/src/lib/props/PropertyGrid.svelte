<!-- The properties of one object, or of several that are edited together, from the provider registered for `target.source`.
     A field gives its edit to the objects it had when the edit began, whatever is selected by then. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { SvelteSet } from 'svelte/reactivity'
  import {
    ApiError,
    onEvent,
    platform,
    resource,
    useProject,
    type Decoration,
    type Event,
    type HistoryId,
    type PropertyEdit,
    type PropertyRow,
    type Target,
    type Task,
  } from '$lib/api'
  import { kindOf } from '$lib/api/send'
  import {
    ContextMenu,
    EmptyState,
    ErrorPanel,
    HelpButton,
    Icon,
    IconButton,
    isTextEntry,
    Menu,
    t,
    Table,
    tooltip,
    type Anchor,
    type MenuItem,
    type TableColumn,
  } from '$lib/kit'
  import { PickValue, type Link } from '$lib/references'
  import { GridEdits } from './grid.svelte'
  import Part from './Part.svelte'
  import type { Place } from './parts'
  import Shown from './Shown.svelte'
  import Value from './Value.svelte'
  import { virtualRows } from './virtual.svelte'

  interface Props {
    /** Null or without objects: nothing is selected. */
    target: Target | null | undefined
    /** Where the edits go. The grid also asks again when something changes in this view, such as a filter. */
    history: HistoryId
    /** Follows a reference: a command such as `param/select/new/NpcParam/100`. References are plain text without it. */
    onnavigate?: (command: string) => void
    /** The target is gone, for a panel that then shows another one. */
    onclose?: () => void
    /** The groups that aren't as they start, by path. A panel that keeps them for later binds it. */
    open?: string[]
    /** The first rows for which this is true stay on top while the others scroll. */
    frozen?: (row: PropertyRow, index: number) => boolean
    /** More entries for the menu of a row, above those that every grid has. */
    menu?: (row: PropertyRow, onName: boolean) => MenuItem[]
    /** Fields with help open it in a popup from an icon instead of on hover. */
    helpOnIcon?: boolean
    /** The preference affects colors only. Revert and conflict warnings remain available. */
    highlightChanges?: boolean
    /** Other events after which the rows are asked for again. */
    outdated?: (event: Event) => boolean
    /** Changed values get another background and not another colour (ParamEditor_Field_List_Display_Modified_Field_Bg). */
    background?: boolean
    /** The widths of the columns, for a panel that keeps them: `name`, then the numbers of the columns. */
    shares?: Record<string, number>
    onresized?: (shares: Record<string, number>) => void
    /** For screen readers. */
    label?: string
  }

  let {
    target,
    history,
    onnavigate,
    onclose,
    open = $bindable([]),
    frozen,
    menu,
    helpOnIcon = false,
    highlightChanges = true,
    outdated,
    background = false,
    shares = $bindable({}),
    onresized,
    label,
  }: Props = $props()

  const api = useProject()
  const grid = new GridEdits(api, () => onnavigate)

  const isLink = ({ kind }: Decoration) =>
    ['Label', 'Reference', 'IsReference', 'Menu', 'Pick', 'Search'].includes(kind)

  // As text, because a panel often makes a new object with the same content
  const asked = $derived(target?.objects.length ? JSON.stringify({ target, open }) : undefined)

  // An answer carries the target it is for: until the next one arrives, what is on screen still belongs to the last one
  const answer = resource(
    async () => {
      if (asked === undefined) return undefined
      const args = JSON.parse(asked) as { target: Target; open: string[] }
      try {
        return { ...(await api.call('props/rows', args)), target: args.target, error: undefined }
      } catch (error) {
        return { target: args.target, error: ApiError.from(error) }
      }
    },
    {
      outdated(event, value) {
        if (event.kind === 'settings-changed' || event.kind === 'locale-changed') return true
        if (event.kind === 'doc-changed' && event.project === api.id) {
          if (!value || value.error !== undefined || event.docs.some((doc) => value.docs.includes(doc))) return true
          // What a value leads to is in other documents: a row that has another name now, or sounds that were read
          return event.cause.kind !== 'Live' && value.rows.some(({ decorations }) => decorations.some(isLink))
        }
        if (event.kind === 'view-changed' && event.project === api.id) {
          if (event.editor === history.editor && event.view === history.view && event.change !== 'History') return true
        }
        return outdated?.(event) ?? false
      },
    },
  )
  $effect(() => onEvent('locale-changed', () => void grid.renew()))
  // The names of options belong to other editors, as those of the enums to the Project Editor
  $effect(() =>
    onEvent('doc-changed', ({ project, cause }) => {
      if (project !== api.id || cause.kind === 'Live') return
      if (cause.kind === 'Replace' || cause.history.editor !== history.editor) void grid.renew()
    }),
  )

  const shown = $derived(asked === undefined || answer.value?.error ? undefined : answer.value)
  const failure = $derived(answer.value?.error)
  const rows = $derived(shown?.rows ?? [])
  const gone = $derived(failure?.code === 'NotFound')
  const targetKey = $derived(JSON.stringify(answer.value?.target))
  // An editor menu takes its selection from the panel. While the next rows
  // load, only actions bound to the object still shown are safe.
  const menuTarget = $derived(targetKey === JSON.stringify(target) ? targetKey : undefined)
  $effect(() => {
    void targetKey
    if (gone) untrack(() => onclose?.())
  })
  $effect(() => {
    grid.shown = targetKey
    grid.problems = {}
    return () => untrack(() => void searching?.cancel())
  })

  /** Two rows can have one path, such as a field that is also among the favourites on top. */
  const keys = $derived.by(() => {
    const times = new Map<string, number>()
    return rows.map(({ path }) => {
      const time = times.get(path) ?? 0
      times.set(path, time + 1)
      return time ? `${path}#${time}` : path
    })
  })
  const fixed = $derived.by(() => {
    const end = frozen ? rows.findIndex((row, index) => !frozen(row, index)) : 0
    return end < 0 ? rows.length : end
  })
  const lists = $derived(
    new Set(rows.filter(({ widget }) => widget.kind === 'List' && widget.resizable).map(({ path }) => path)),
  )

  let inner = $state<HTMLElement>()
  let line = $state(0)
  /** The rows with the focus and with a drag: they must not go when they are scrolled away. */
  let focused = $state<string>()
  let pressed = $state<string>()

  const virtual = virtualRows(() => ({
    keys: keys.slice(fixed),
    scroller: inner?.parentElement ?? undefined,
    height: line || 24,
    keep: [focused, pressed].filter((key) => key !== undefined),
  }))

  const columns = $derived<TableColumn[]>([
    { id: 'name', label: t('PROPS_Field') },
    ...(shown?.columns ?? []).map(({ label }, at) => ({
      id: String(at),
      label: label || t('PROPS_Value'),
      share: at === 0 ? 1.4 : 1,
    })),
  ])

  const keyOf = (event: globalThis.Event) =>
    (event.target as Element).closest<HTMLElement>('[data-row]')?.dataset.row ?? undefined

  const place = (row: PropertyRow): Place => ({ target: shown!.target, history, path: row.path })
  const isOpen = (index: number) => (rows[index + 1]?.depth ?? 0) > rows[index]!.depth

  function toggle(path: string) {
    open = open.includes(path) ? open.filter((other) => other !== path) : [...open, path]
  }

  /** The list an entry can be removed from. */
  function entryOf({ path }: PropertyRow): { list: string; index: number } | undefined {
    const found = /^(.*)\[(\d+)\]$/.exec(path)
    return found && lists.has(found[1]!) ? { list: found[1]!, index: Number(found[2]) } : undefined
  }

  // The rows after an entry move, so the next click waits until they have: it would hit another entry
  let busy = $state(false)
  $effect(() => {
    void answer.value
    busy = false
  })
  async function resize(row: PropertyRow, edit: Extract<PropertyEdit, { index: number }>) {
    if (busy) return
    busy = true
    const worked = await grid.attempt(row, () => grid.change(edit, place(row)))
    if (!worked) busy = false
  }
  const add = (row: PropertyRow, entry?: string) =>
    void resize(row, { kind: 'Insert', path: row.path, index: row.children, ...(entry ? { entry } : {}) })
  const kindsOf = ({ widget }: PropertyRow) => (widget.kind === 'List' ? (widget.entries ?? []) : [])

  function mark(row: PropertyRow, at: number): string | undefined {
    const cell = row.cells[at]
    const kind = shown?.columns[at]?.kind ?? 'Edited'
    if (at === 0) {
      if (cell?.conflict) return 'conflict'
      if (highlightChanges && cell?.differs) return background ? 'modified-back' : 'modified'
      return row.decorations.some(({ kind }) => kind === 'Reference' || kind === 'IsReference')
        ? 'reference'
        : undefined
    }
    if (kind !== 'Compared' && row.cells[0]?.conflict) return 'other-conflict'
    if (!cell?.differs || (!highlightChanges && kind !== 'Compared')) return 'other'
    return kind === 'Compared' ? 'compared' : background ? 'other-modified-back' : 'other-modified'
  }

  /** The field whose value is being picked from a list. */
  let picking = $state.raw<{ place: Place; label: string; link: Link; anchor: Anchor }>()
  $effect(() => {
    if (!shown) picking = undefined
  })

  function pick(value: string) {
    if (!picking) return
    const { place } = picking
    void grid.attempt(place, () => grid.edit([value], place))
  }

  /** One at a time, and only as long as its object is shown. */
  let searching = $state.raw<Task<string | null>>()

  /** Reads what wasn't read yet to find what a value leads to, and goes there. The rows then say what was found. */
  async function search(link: Link, id: number) {
    const task = (searching = api.startTask('references/search', { link, id }))
    try {
      const command = await task.done
      if (command !== null) onnavigate?.(command)
      answer.refresh()
    } catch (error) {
      if (ApiError.from(error).code !== 'Cancelled') throw error
    } finally {
      if (searching === task) searching = undefined
    }
  }

  /** What the tasks of menu entries were started with, until they end. */
  const running = new SvelteSet<string>()
  const startedWith = (command: string, args: unknown) => JSON.stringify([command, args])

  /** Runs what an entry of the menu names. The editor that made the entry knows that the arguments fit. */
  async function act(command: string, args: unknown) {
    if (kindOf(command) !== 'task') return api.call(command as never, args as never)
    const key = startedWith(command, args)
    if (running.has(key)) return
    running.add(key)
    try {
      await api.startTask(command as never, args as never).done
    } catch (error) {
      if (ApiError.from(error).code !== 'Cancelled') throw error
    } finally {
      running.delete(key)
    }
  }

  /** Ctrl+click on a value goes where it leads, and with Shift too in a new view, as in the C# program. */
  function follow(event: MouseEvent) {
    const target = event.target as Element
    // The list that a field opens is in the cell too
    const hit = target.closest('.kit-popup, button.reference, [data-column]')
    if (!(event.ctrlKey || event.metaKey) || hit?.getAttribute('data-column') !== '0') return
    const row = rows[keys.indexOf(keyOf(event) ?? '')]
    const to = row?.decorations.find((decoration) => decoration.kind === 'Reference' && decoration.command !== null)
    if (to?.kind !== 'Reference' || to.command === null || !onnavigate) return
    event.preventDefault()
    event.stopPropagation()
    onnavigate((event.shiftKey && to.newView) || to.command)
  }

  /** A right click on a field that isn't being edited is for the menu of its row. With the focus it would get the system's. */
  function press(event: MouseEvent) {
    const target = event.target as Element
    if (event.button === 2 && isTextEntry(target) && target !== document.activeElement) event.preventDefault()
  }

  const copy = (row: PropertyRow, text: string) => void grid.attempt(row, () => platform.writeClipboard(text))

  function entries(event: MouseEvent): MenuItem[] {
    const key = keyOf(event)
    const row = rows[keys.indexOf(key ?? '')]
    if (!row || !shown) return []
    const at = Number((event.target as Element).closest<HTMLElement>('[data-column]')?.dataset.column ?? 0)
    const cell = row.cells[at]
    const here = place(row)
    const element = (event.target as Element).closest('[data-row]')!
    const anchor = (element.querySelector('[data-column="0"]') ?? element).getBoundingClientRect()
    const own = row.decorations.flatMap((decoration): MenuItem[] => {
      const { kind } = decoration
      if (kind === 'Menu') {
        const { label, tip, command } = decoration
        return [{ label, tip, disabled: !onnavigate || !command, onselect: () => onnavigate?.(command!) }]
      }
      if (kind === 'Search') {
        const { label, tip, id } = decoration
        const link = decoration.link as Link
        const onselect = () => void grid.attempt(here, () => search(link, id))
        return [{ label, tip, disabled: !onnavigate || !!searching, onselect }]
      }
      if (kind === 'Action') {
        const { label, tip, command, args } = decoration
        const onselect = () => void grid.attempt(here, () => act(command, args))
        return [{ label, tip, disabled: running.has(startedWith(command, args)), onselect }]
      }
      if (kind === 'Pick' && !row.readOnly) {
        const { label } = decoration
        const link = decoration.link as Link
        return [{ label, onselect: () => (picking = { place: here, label, link, anchor }) }]
      }
      return []
    })
    if (menuTarget) {
      own.push(...(menu?.(row, !!(event.target as Element).closest('[role="rowheader"]')) ?? []))
    }
    const isValue = row.widget.kind !== 'Group' && row.widget.kind !== 'List'
    return [
      ...own,
      ...(own.length ? (['-'] as const) : []),
      ...(isValue
        ? [
            {
              label: t('PROPS_Copy_Value'),
              disabled: cell?.mixed ? t('KIT_Multiple_Values') : !cell?.text.length,
              onselect: () => copy(row, cell?.text.join(', ') ?? ''),
            },
          ]
        : []),
      { label: t('PROPS_Copy_Name'), onselect: () => copy(row, row.name) },
      { label: t('PROPS_Copy_Path'), onselect: () => copy(row, row.path) },
      ...(row.cells[0]?.differs && !row.readOnly
        ? ([
            '-',
            {
              label: t('PROPS_Revert'),
              onselect: () => void grid.attempt(row, () => grid.change({ kind: 'Revert', path: row.path }, here)),
            },
          ] as const)
        : []),
    ]
  }

  /** Scrolls to a row. False when it isn't there, because its group is closed or a filter hides it. */
  export function reveal(path: string, expected?: Target): boolean {
    // A panel can already have a new target while this grid is still loading its rows.
    if (expected && (targetKey !== JSON.stringify(expected) || !inner || !line || answer.loading)) return false
    const index = rows.findIndex((row, index) => index >= fixed && row.path === path)
    if (index >= 0) virtual.scrollTo(index - fixed)
    return index >= 0 || rows.some((row) => row.path === path)
  }
</script>

<svelte:window onpointerupcapture={() => (pressed = undefined)} onpointercancelcapture={() => (pressed = undefined)} />

{#snippet decoration(item: Decoration, row: PropertyRow)}
  {#if item.kind === 'Hint'}
    <span class="hint" {@attach tooltip(item.tip ? { text: item.tip, wide: true } : undefined)}>{item.text}</span>
  {:else if item.kind === 'Warning'}
    <span class="warning" {@attach tooltip(item.tip ? { text: item.tip, wide: true } : undefined)}>
      <Icon name="ExclamationTriangle" />
      {item.text}
    </span>
  {:else if item.kind === 'Reference'}
    {const command = $derived(item.command)}
    {const tip = $derived(tooltip(item.tip))}
    {#if command !== null && onnavigate}
      <button
        type="button"
        class="reference"
        onclick={(event) => onnavigate((event.shiftKey && item.newView) || command)}
        {@attach tip}
      >
        {item.text}
      </button>
    {:else}
      <span class={['reference', { missing: command === null }]} {@attach tip}>{item.text}</span>
    {/if}
  {:else if item.kind === 'Custom'}
    <Part name={item.name} data={item.data} {row} cell={row.cells[0]!} place={place(row)} {grid} />
  {/if}
{/snippet}

{#snippet line_(index: number)}
  {const row = $derived(rows[index])}
  {#if row && shown}
    {const kind = $derived(row.widget.kind)}
    {const isGroup = $derived(kind === 'Group' || kind === 'List')}
    {const entry = $derived(entryOf(row))}
    {#if isGroup && !row.label}
      <hr />
    {:else}
      <div class={['kit-table-row row', { heading: isGroup }]} role="row" data-row={keys[index]} data-path={row.path}>
        <div role="rowheader" class="head" style:padding-left="{0.4 + row.depth * 0.9}rem">
          <div class="name">
            {#if isGroup && row.children > 0}
              {const opened = $derived(isOpen(index))}
              <button
                type="button"
                class="toggle"
                aria-expanded={opened}
                aria-label={t(opened ? 'PROPS_Close' : 'PROPS_Open', row.label)}
                onclick={() => toggle(row.path)}
              >
                <Icon name={opened ? 'CaretDown' : 'CaretRight'} />
              </button>
            {/if}
            {#if helpOnIcon && row.help}
              {#key row.path}
                <HelpButton title={row.label} texts={row.help.split('\n\n')} />
              {/key}
            {/if}
            <span
              class="kit-cut"
              {@attach tooltip(!helpOnIcon && row.help ? { text: row.help, wide: true } : undefined)}
            >
              {row.label}
            </span>
          </div>
          {#each row.decorations as item, index (index)}
            {#if item.kind === 'Label'}
              <span class={['label', { inactive: !item.active }]}>{item.text}</span>
            {/if}
          {/each}
        </div>
        {#each shown.columns as _, at (at)}
          {const cell = $derived(row.cells[at])}
          <div role="cell" class="cell" data-column={at} data-mark={mark(row, at)}>
            {#if cell}
              <div class="value">
                {#if isGroup}
                  <span class="kind kit-cut">{cell.text.join(', ')}</span>
                {:else if at > 0 || row.readOnly || !cell.text.length}
                  <Shown {row} {cell} source={shown.target.source} {grid} />
                {:else}
                  <Value {row} {cell} place={place(row)} {grid} />
                {/if}
                {#if at === 0 && kind === 'List' && lists.has(row.path)}
                  {#if kindsOf(row).length}
                    <Menu
                      plain
                      icon="Plus"
                      label={t('EDITOR_PropEdit_Add_List_Entry_Typed_TT')}
                      disabled={busy}
                      items={() => kindsOf(row).map((label) => ({ label, onselect: () => add(row, label) }))}
                    />
                  {:else}
                    <IconButton
                      plain
                      icon="Plus"
                      label={t('EDITOR_PropEdit_Add_List_Entry_TT')}
                      disabled={busy}
                      onclick={() => add(row)}
                    />
                  {/if}
                {/if}
                {#if at === 0 && entry}
                  <IconButton
                    plain
                    icon="Minus"
                    label={t('EDITOR_PropEdit_Remove_List_Entry_TT')}
                    disabled={busy}
                    onclick={() => void resize(row, { kind: 'Remove', path: entry.list, index: entry.index })}
                  />
                {/if}
              </div>
              {#if at === 0}
                {#if (isGroup || row.readOnly) && grid.problems[row.path]}
                  <span class="kit-message" role="alert">{grid.problems[row.path]}</span>
                {/if}
                {#each row.decorations as item, index (index)}{@render decoration(item, row)}{/each}
              {/if}
            {/if}
          </div>
        {/each}
      </div>
    {/if}
  {/if}
{/snippet}

{#if asked === undefined}
  <EmptyState title={t('PROPS_Nothing_Selected')} />
{:else if gone}
  <EmptyState title={t('PROPS_Gone')} />
{:else if failure}
  <ErrorPanel error={failure} onretry={answer.refresh} />
{:else if shown && !rows.length}
  <EmptyState title={t('PROPS_Empty')} />
{:else if shown}
  <ContextMenu items={entries} label={label ?? t('PROPS_Field')} resetKey={menuTarget} fields>
    <Table
      {columns}
      label={label ?? t('PROPS_Field')}
      bare={shown.columns.length === 1 && !shown.columns[0]!.label}
      bind:shares
      {onresized}
    >
      <div
        class="inner"
        role="presentation"
        bind:this={inner}
        onclickcapture={follow}
        onmousedowncapture={press}
        onfocusin={(event) => (focused = keyOf(event))}
        onfocusout={() => (focused = undefined)}
        onpointerdown={(event) => (pressed = keyOf(event))}
      >
        <!-- Measures a row, which changes with the UI scale -->
        <div class="measure" bind:clientHeight={line}></div>
        {#if fixed > 0}
          <div class="frozen" role="presentation">
            {#each keys.slice(0, fixed) as key, index (key)}{@render line_(index)}{/each}
          </div>
        {/if}
        <div class="all" role="presentation" style:height="{virtual.height}px">
          {#each virtual.items as item (item.key)}
            <div
              class="place"
              role="presentation"
              data-index={item.index}
              style:transform="translateY({item.start}px)"
              {@attach virtual.row}
            >
              {@render line_(item.index + fixed)}
            </div>
          {/each}
        </div>
      </div>
    </Table>
  </ContextMenu>
  {#if picking}
    {#key picking}
      <PickValue
        link={picking.link}
        label={picking.label}
        anchor={picking.anchor}
        onpick={pick}
        onclose={() => (picking = undefined)}
      />
    {/key}
  {/if}
{/if}

<style>
  .measure {
    position: absolute;
    visibility: hidden;
    width: 0;
    height: calc(var(--kit-control) + 2px);
  }

  .frozen {
    position: sticky;
    z-index: 2;
    top: 0;
    max-height: 60vh;
    border-bottom: 1px solid var(--kit-line);
    background: var(--ImGui_ChildBg);
    overflow: hidden auto;
  }

  .all {
    position: relative;
    /* A row that grows must not move what is seen: the virtual rows see to that */
    overflow-anchor: none;
  }

  .place {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
  }

  /* Before the rule of the table, which centres them */
  .inner .row {
    align-items: start;
    padding: 1px 0;
  }

  hr {
    margin: 0.3rem 0;
    border: 0;
    border-top: 1px solid var(--kit-line);
  }

  .head {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .name {
    display: flex;
    min-width: 0;
    align-items: center;
    min-height: var(--kit-control);
  }

  .heading .name {
    font-weight: 600;
  }

  .toggle {
    flex: none;
    width: 1.2rem;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
  }

  .label {
    padding-left: 0.8rem;
    color: var(--ImGui_EnumName_Text);
    overflow-wrap: anywhere;
  }

  .label.inactive {
    color: var(--ImGui_ParamRefInactive_Text);
  }

  .cell {
    --props-back: transparent;
    display: flex;
    flex-direction: column;
  }

  .value {
    display: flex;
    align-items: start;
    gap: 0.3rem;
    min-width: 0;
    min-height: var(--kit-control);
  }

  .kind {
    flex: 1;
    line-height: var(--kit-control);
    color: var(--kit-muted);
  }

  .hint {
    color: var(--kit-muted);
    overflow-wrap: anywhere;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
    overflow-wrap: anywhere;
  }

  .reference {
    align-self: start;
    max-width: 100%;
    padding: 0;
    border: 0;
    background: none;
    color: var(--ImGui_IsRef_Text);
    font: inherit;
    text-align: start;
    overflow-wrap: anywhere;
  }

  .reference.missing {
    color: var(--ImGui_ParamRefMissing_Text);
  }

  button.reference:hover {
    text-decoration: underline;
  }

  /* The colours of ParamFieldWindow.cs */
  [data-mark='conflict'] :global(:is(.kit-input, .kit-combo)),
  [data-mark='conflict'] .kind {
    color: var(--ImGui_AuxConflict_Text);
  }

  [data-mark='modified'] :global(:is(.kit-input, .kit-combo)),
  [data-mark='modified'] .kind {
    color: var(--ImGui_Vanilla_Modified_Text);
  }

  /* A mark is all a checkbox has */
  [data-mark='modified'] :global(.kit-check) {
    border-color: var(--ImGui_Vanilla_Modified_Text);
  }

  [data-mark='modified-back'] :global(:is(.kit-input, .kit-combo, .kit-check)) {
    background: var(--ParamDiffBackgroundColor);
  }

  [data-mark='reference'] :global(:is(.kit-input, .kit-combo)) {
    color: var(--ImGui_IsRef_Text);
  }

  [data-mark^='other'] {
    --props-back: var(--ImGui_Input_Vanilla_Background);
  }

  [data-mark='other-conflict'] {
    --props-back: var(--ImGui_Input_Conflict_Background);
  }

  [data-mark='other-modified'] {
    color: var(--ImGui_PrimaryChanged_Text);
  }

  [data-mark='other-modified-back'] {
    --props-back: var(--ParamDiffBackgroundColor);
  }

  [data-mark='compared'] {
    --props-back: var(--ParamCompareDiffBackgroundColor);
  }
</style>
