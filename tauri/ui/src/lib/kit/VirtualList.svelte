<!-- A list that Rust keeps: `list/open` with a source and its arguments. The selection lives in Rust too; this sends what
     the user does and shows what comes back.

     Keys: arrows, Page Up and Down, Home and End move and select; with Shift they select up to there. Space selects or, with
     Ctrl, toggles. Ctrl+A selects all, Enter opens, and typing goes to the row that begins so. Alt and Ctrl with an arrow
     are left to shortcuts, such as moving a row. -->
<script lang="ts">
  import { onDestroy, tick, untrack, type Snippet } from 'svelte'
  import { useProject, type Event as RustEvent, type HistoryId, type ListRow } from '$lib/api'
  import Alias from './Alias.svelte'
  import { drag as draggable, drop, type DragData } from './drag'
  import ErrorPanel from './ErrorPanel.svelte'
  import { isTextEntry, newId } from './focus'
  import Icon from './Icon.svelte'
  import { listOf, type Outdated } from './list.svelte'
  import MenuList from './MenuList.svelte'
  import type { MenuItem } from './menu'
  import { pointAnchor, type Anchor } from './place'
  import Popup from './Popup.svelte'
  import Rows from './Rows.svelte'
  import VanillaMark from './VanillaMark.svelte'

  export type DropWhere = 'before' | 'after' | 'into'

  interface Props {
    source: string
    args?: unknown
    /** The name for screen readers. */
    label: string
    /** What a row shows. Left out: its first cell in the vanilla colour and the second as an alias. */
    row?: Snippet<[ListRow]>
    /** Shown when there are no rows. */
    empty?: Snippet
    /** In rem. */
    rowHeight?: number
    /** Whose `view-changed` events count. Without it, those of every view of the project. */
    view?: HistoryId
    /** Which events make the list or its rows outdated, instead of `docs` and `view`. */
    outdated?: (event: RustEvent, docs: number[]) => Outdated | undefined
    selectable?: boolean
    multiple?: boolean
    /** The active row, if the panel knows it. The list scrolls there when it changes. */
    active?: number
    /** Enter or a double click. */
    onactivate?: (row: ListRow) => void
    /** Open or close a branch or a heading. The list shows it when Rust says so. */
    ontoggle?: (row: ListRow, open: boolean) => void
    /** The menu of a row, or of the empty space. The row is selected first, unless it is already. */
    menu?: (row: ListRow | undefined) => MenuItem[]
    /** Makes rows draggable. */
    drag?: (row: ListRow) => DragData | undefined
    /** Whether something can be dropped at a row; undefined is the space after the last. */
    over?: (data: unknown, row: ListRow | undefined, where: DropWhere) => boolean
    ondrop?: (data: unknown, row: ListRow | undefined, where: DropWhere) => void
    /** Rows have levels. Use Tree. */
    tree?: boolean
  }

  let {
    source,
    args = null,
    label,
    row: content,
    empty,
    rowHeight,
    view,
    outdated,
    selectable = true,
    multiple = true,
    active,
    onactivate,
    ontoggle,
    menu,
    drag,
    over,
    ondrop,
    tree = false,
  }: Props = $props()

  const list = listOf({
    api: useProject(),
    source: () => source,
    args: () => args,
    view: () => view,
    outdated: () => outdated,
    onrebuilt: (because) => {
      const mine = follow(because).finally(() => {
        if (following === mine) following = undefined
      })
      following = mine
    },
  })
  onDestroy(() => list.end())

  const id = newId('list')
  let rows = $state<ReturnType<typeof Rows>>()
  let element = $state<HTMLDivElement>()

  /** Where the keyboard is. */
  let cursor = $state<{ index: number; id: number | undefined }>()
  /** Where a selection with Shift begins. */
  let anchor: number | undefined
  /** Where the last one ended. Rust can make it the active row; the next still begins at the anchor. */
  let ranged: number | undefined
  /** While the cursor finds its row in a list that was made anew. */
  let following: Promise<void> | undefined
  /** The active row as Rust last said. */
  let known: number | undefined
  /** The row that has the focus in it. It stays while it is scrolled away, or its field would go. */
  let held = $state.raw<{ index: number; row: ListRow }>()

  const rowOf = (index: number) => list.row(index) ?? (held?.index === index ? held.row : undefined)
  // An id is a number and a row that isn't there yet a text, so they don't meet
  const keyOf = (index: number) => rowOf(index)?.id ?? `at${index}`
  const keep = $derived(held ? [held.index] : [])

  // By content: a component makes the object anew each time
  const wanted = $derived(JSON.stringify(args))
  let before = untrack(() => ({ source, wanted }))
  $effect(() => {
    const now = { source, wanted }
    if (now.source === before.source && now.wanted === before.wanted) return
    const what = now.source === before.source ? 'args' : 'source'
    before = now
    untrack(() => list.changed(what))
  })

  /** An active row that the list has only once it is made anew, as after a paste. */
  let missing: number | undefined
  // Also when it was selected elsewhere, or the rows are those of something else
  $effect(() => beginAt(active))

  $effect(() => {
    if (active !== undefined && list.ready) void untrack(() => revealActive(active))
  })

  function beginAt(row: number | undefined) {
    if (row !== undefined && row !== ranged) anchor = row
  }

  async function revealActive(id: number) {
    missing = id
    if ((await reveal(id)) && missing === id) missing = undefined
  }

  // Rust's answer moves the cursor to the active row, unless the user is ahead of it
  $effect(() => {
    const { first, rows } = list.loaded
    untrack(() => {
      if (list.selecting) return
      const at = rows.findIndex((row) => row.active)
      const row = rows[at]
      if (row && row.id !== known) {
        known = row.id
        beginAt(row.id)
        cursor = { index: first + at, id: row.id }
        return
      }
      const here = rows.findIndex((row) => row.id === cursor?.id)
      if (cursor && here >= 0) cursor = { index: first + here, id: cursor.id }
    })
  })

  /** After the list was made anew: rows have moved. */
  async function follow(because: 'args' | 'change') {
    const [mine, theirs] = await Promise.all([cursor && list.indexOf(cursor.id), held && list.indexOf(held.row.id)])
    if (cursor) {
      // After a search the keyboard begins at the top
      const index = mine ?? (because === 'args' ? -1 : Math.min(cursor.index, list.count - 1))
      cursor = index < 0 ? undefined : { index, id: mine === null ? undefined : cursor.id }
    }
    if (held) held = typeof theirs === 'number' ? { index: theirs, row: rowOf(theirs) ?? held.row } : undefined
    if (because !== 'args') {
      if (missing !== undefined && missing === active) await revealActive(missing)
      return
    }
    // Clearing a search shows the selected row again
    await tick()
    const wanted = active ?? known
    const index = wanted === undefined ? null : await list.indexOf(wanted)
    if (index === null) rows?.scrollToTop()
    else rows?.scrollTo(index)
  }

  export function focus() {
    element?.focus({ preventScroll: true })
  }

  /** Scrolls to a row if it is in the list, and says whether it is. */
  export async function reveal(id: number): Promise<boolean> {
    const index = await list.indexOf(id)
    // Rust may be ahead of what is shown here
    if (index === null || index >= list.count) return false
    // The rows may not have been measured yet
    await tick()
    rows?.scrollTo(index)
    return true
  }

  export function refresh() {
    list.retry()
  }

  const canStop = (row: ListRow) => !row.heading || row.open !== null

  type Extend = 'select' | 'range' | 'toggle'

  function choose(row: ListRow, index: number, how: Extend) {
    cursor = { index, id: row.id }
    if (!selectable || row.heading) return
    if (how === 'range' && multiple && anchor !== undefined && anchor !== row.id) {
      ranged = row.id
      void list.select({ kind: 'Range', from: anchor, to: row.id }, 'Replace')
      return
    }
    anchor = row.id
    ranged = undefined
    void list.select({ kind: 'One', id: row.id }, how === 'toggle' && multiple ? 'Toggle' : 'Replace')
  }

  let step = 0
  /** The new rows, if others were asked for: a key pressed right after a search is for what it finds. */
  async function current() {
    while (list.rebuilding || following) await (list.rebuilding ?? following)
  }

  /** Goes to an index, or to the next row in that direction that isn't a heading. */
  const go = (index: () => number, direction: 1 | -1, how: Extend) => list.step(goNow(index, direction, how))

  async function goNow(index: () => number, direction: 1 | -1, how: Extend) {
    const mine = ++step
    if (list.rebuilding || following) {
      await current()
      if (mine !== step) return
    }
    const last = list.count - 1
    if (last < 0) return
    const start = Math.max(0, Math.min(index(), last))
    let at = start
    let way: number = direction
    let row = await list.fetch(at)
    while (row && !canStop(row)) {
      at += way
      if (at < 0 || at > last) {
        // Only headings on this side: the first row on the other
        if (way !== direction) return
        rows?.scrollTo(Math.max(0, Math.min(at, last)))
        way = -direction
        at = start + way
      }
      row = await list.fetch(at)
    }
    if (!row || mine !== step) return
    if (way === direction) rows?.scrollTo(at)
    choose(row, at, how)
  }

  /** The branch a row is in. */
  async function goToParent(from: number, depth: number) {
    const mine = ++step
    for (let end = from; end > 0; end -= 200) {
      const first = Math.max(0, end - 200)
      const above = await list.fetchMany(first, end - first)
      const at = above.findLastIndex((row) => row.depth < depth)
      if (mine !== step) return
      if (at >= 0) return go(() => first + at, -1, 'select')
    }
  }

  let typed = ''
  let typedAt = 0
  const typeAhead = (letter: string) => list.step(typeAheadNow(letter))

  async function typeAheadNow(letter: string) {
    const now = performance.now()
    const more = now - typedAt < 800 && typed !== ''
    typedAt = now
    // The same letter again goes to the next row that begins with it
    const again = more && typed === letter
    typed = more && !again ? typed + letter : letter
    const text = typed
    const mine = ++step
    await current()
    if (mine !== step) return
    const from = cursor ? cursor.index + (text.length === 1 ? 1 : 0) : 0
    const at = await list.find(text, from)
    if (at !== null && mine === step) await goNow(() => at, 1, 'select')
  }

  function key(event: KeyboardEvent) {
    // Not what is typed in a field in a row
    if (event.target !== element || event.isComposing) return
    if (handle(event)) {
      event.preventDefault()
      event.stopPropagation()
    }
  }

  function handle(event: KeyboardEvent): boolean {
    const { key, shiftKey: shift, altKey: alt } = event
    const ctrl = event.ctrlKey || event.metaKey
    if (alt) return false
    if (ctrl) {
      if (key.toLowerCase() === 'a' && !shift && multiple && selectable) {
        void list.select({ kind: 'All' }, 'Replace')
        return true
      }
      if (key !== ' ' || !cursor) return false
    }
    const at = () => cursor?.index ?? -1
    const how = shift ? 'range' : 'select'
    const here = cursor && rowOf(cursor.index)
    switch (key) {
      case 'ArrowDown':
        void go(() => at() + 1, 1, how)
        return true
      case 'ArrowUp':
        void go(() => at() - 1, -1, how)
        return true
      case 'PageDown':
        void go(() => at() + (rows?.pageSize() ?? 1), 1, how)
        return true
      case 'PageUp':
        void go(() => at() - (rows?.pageSize() ?? 1), -1, how)
        return true
      case 'Home':
        void go(() => 0, 1, how)
        return true
      case 'End':
        void go(() => list.count - 1, -1, how)
        return true
      case 'ArrowRight':
        if (!here || here.open === null) return false
        if (!here.open) ontoggle?.(here, true)
        else if (tree) void go(() => at() + 1, 1, how)
        return true
      case 'ArrowLeft':
        if (!here) return false
        if (here.open) ontoggle?.(here, false)
        else if (tree && here.depth) void goToParent(at(), here.depth)
        else return false
        return true
      case 'Enter':
        if (!here) return false
        if (here.heading) ontoggle?.(here, !here.open)
        else if (onactivate) onactivate(here)
        else return false
        return true
      case ' ':
        // Within a word it belongs to the word
        if (typed && !ctrl && performance.now() - typedAt < 800) void typeAhead(' ')
        else if (here?.heading) ontoggle?.(here, !here.open)
        else if (here) choose(here, at(), ctrl ? 'toggle' : how)
        return true
    }
    if (key.length !== 1) return false
    // A letter alone may be a shortcut only where the list has nothing to search
    void typeAhead(key)
    return true
  }

  /** The row of an event. */
  function rowFrom(event: Event): { index: number; row: ListRow } | undefined {
    const at = (event.target as Element).closest<HTMLElement>('[data-index], .kit-popup')
    const index = Number(at?.dataset.index)
    // Not from a popup that belongs to something in the row
    const row = at?.dataset.index ? rowOf(index) : undefined
    return row && { index, row }
  }

  const inControl = (event: Event) => !!(event.target as Element).closest('input, textarea, select, button, a')

  /** A press on one of several selected rows may begin a drag of all of them, so it selects when it is let go. */
  let waiting: { index: number; row: ListRow } | undefined

  function press(event: PointerEvent) {
    waiting = undefined
    if (event.button !== 0 || inControl(event)) return
    const at = rowFrom(event)
    if (!at) return
    step++
    if (at.row.open !== null && (at.row.heading || (event.target as Element).closest('[data-twisty]'))) {
      cursor = { index: at.index, id: at.row.id }
      ontoggle?.(at.row, !at.row.open)
    } else if (event.shiftKey) choose(at.row, at.index, 'range')
    else if (event.ctrlKey || event.metaKey) choose(at.row, at.index, 'toggle')
    else if (drag && at.row.selected) waiting = at
    else choose(at.row, at.index, 'select')
  }

  function release() {
    if (waiting) choose(waiting.row, waiting.index, 'select')
    waiting = undefined
  }

  function double(event: MouseEvent) {
    const at = rowFrom(event)
    if (at && !at.row.heading && !inControl(event) && !(event.target as Element).closest('[data-twisty]')) {
      onactivate?.(at.row)
    }
  }

  let items = $state.raw<MenuItem[]>([])
  let menuOpen = $state(false)
  let menuAt = $state.raw<Anchor>()

  async function openMenu(event: MouseEvent) {
    if (!menu || (isTextEntry(event.target as Element) && event.target === document.activeElement)) return
    event.preventDefault()
    event.stopPropagation()
    // From the keyboard it belongs to the row the keyboard is at
    const byKey = event.target === element && (event.button !== 2 || event.clientX === 0)
    const at = byKey && cursor ? { index: cursor.index, row: rowOf(cursor.index) } : rowFrom(event)
    const box = byKey && cursor ? document.getElementById(`${id}-${cursor.index}`)?.getBoundingClientRect() : undefined
    menuAt = box ? pointAnchor(box.left + 24, box.bottom) : pointAnchor(event.clientX, event.clientY)
    if (at?.row && !at.row.selected && !at.row.heading) {
      choose(at.row, at.index, 'select')
    }
    items = menu(at?.row)
    menuOpen = items.length > 0
  }

  const dragging = draggable({
    start: (event) => !!drag && !!rowFrom(event),
    data: (event) => {
      waiting = undefined
      const at = rowFrom(event)
      return at && drag?.(at.row)
    },
  })

  let place = $state.raw<{ index: number; where: DropWhere }>()

  function findPlace(data: unknown, y: number): typeof place {
    if (!over) return undefined
    const { index, part } = rows?.rowAt(y) ?? { index: 0, part: 0 }
    if (index >= list.count) {
      return over(data, undefined, 'after') ? { index: list.count, where: 'after' } : undefined
    }
    const row = rowOf(index)
    if (!row) return undefined
    const half: DropWhere = part < 0.5 ? 'before' : 'after'
    const order: DropWhere[] = part > 0.25 && part < 0.75 ? ['into', half] : [half, 'into']
    const where = order.find((where) => over(data, row, where))
    return where && { index, where }
  }

  const dropping = drop({
    over: (data, { y }) => {
      place = findPlace(data, y)
      return !!place
    },
    leave: () => (place = undefined),
    drop: (data, { y }) => {
      const at = findPlace(data, y)
      place = undefined
      if (at) ondrop?.(data, rowOf(at.index), at.where)
    },
  })

  function focusIn(event: FocusEvent) {
    held = event.target === element ? undefined : rowFrom(event)
  }

  function focusOut(event: FocusEvent) {
    if (!(event.relatedTarget as Element | null)?.closest?.(`#${id}`)) held = undefined
  }
</script>

{#snippet one(index: number)}
  {const row = $derived(rowOf(index))}
  {#if row}
    <div
      class={[
        'item',
        row.heading && 'heading',
        row.selected && 'selected',
        row.active && 'active',
        cursor?.index === index && 'cursor',
        place?.index === index && place.where,
      ]}
      id="{id}-{index}"
      data-index={index}
      data-id={row.id}
      role={tree ? 'treeitem' : 'option'}
      aria-selected={row.heading ? undefined : row.selected}
      aria-expanded={row.open ?? undefined}
      aria-level={tree ? row.depth + 1 : undefined}
      aria-setsize={list.count}
      aria-posinset={index + 1}
      style:padding-left="{0.4 + row.depth * 1}rem"
    >
      {#if tree || row.open !== null}
        <span class="twisty" data-twisty={row.open === null ? undefined : ''}>
          {#if row.open !== null}<Icon name={row.open ? 'CaretDown' : 'CaretRight'} />{/if}
        </span>
      {/if}
      {#if content}
        {@render content(row)}
      {:else}
        <span class="kit-cut main"><VanillaMark status={row.vanilla}>{row.cells[0]}</VanillaMark></span>
        {#if row.cells[1]}<Alias text={row.cells[1]} mode="cut" />{/if}
      {/if}
    </div>
  {/if}
{/snippet}

<div class="list" {id} data-list={source}>
  {#if list.error && !list.ready}
    <ErrorPanel error={list.error} onretry={list.retry} />
  {:else}
    {#if list.error}<ErrorPanel error={list.error} onretry={list.retry} compact />{/if}
    {#if list.ready && !list.count && empty}<div class="empty">{@render empty()}</div>{/if}
    <Rows
      bind:this={rows}
      bind:element
      class="kit-list"
      count={list.count}
      row={one}
      key={keyOf}
      {keep}
      {rowHeight}
      onrange={list.setRange}
      role={tree ? 'tree' : 'listbox'}
      tabindex={0}
      data-focus-home
      aria-label={label}
      aria-multiselectable={multiple && selectable}
      aria-activedescendant={cursor && rowOf(cursor.index) ? `${id}-${cursor.index}` : undefined}
      aria-busy={!list.ready}
      onkeydown={key}
      onpointerdown={press}
      onpointerup={release}
      ondblclick={double}
      oncontextmenu={openMenu}
      onfocusin={focusIn}
      onfocusout={focusOut}
      {@attach dragging}
      {@attach dropping}
    />
    {#if place && place.index >= list.count}<div class="end"></div>{/if}
  {/if}
  <Popup bind:open={menuOpen} anchor={menuAt}>
    <MenuList {items} {label} onclose={() => (menuOpen = false)} />
  </Popup>
</div>

<style>
  .list {
    display: flex;
    position: relative;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--ImGui_ChildBg);
  }

  .list :global(.kit-list) {
    flex: 1;
  }

  .list :global(.kit-list:focus-visible) {
    outline-offset: -1px;
  }

  .empty {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }

  .empty > :global(*) {
    pointer-events: auto;
  }

  .end {
    height: 2px;
    background: var(--kit-accent);
  }

  .item {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    height: 100%;
    padding-right: 0.4rem;
    white-space: nowrap;
  }

  .main {
    flex: 0 0 auto;
    max-width: 100%;
  }

  .twisty {
    flex: none;
    width: 1rem;
    margin-right: -0.4rem;
    color: var(--kit-muted);
    text-align: center;
  }

  .item:hover {
    background: var(--ImGui_Selection_Hover);
  }

  .selected,
  .selected:hover {
    background: var(--ImGui_Selection);
  }

  .active {
    box-shadow: inset 2px 0 var(--kit-accent);
  }

  .heading,
  .heading:hover {
    background: var(--ImGui_MainBg);
    color: var(--kit-muted);
    font-weight: 600;
  }

  :global(.kit-list:focus-visible) .cursor {
    outline: 1px solid var(--kit-accent);
    outline-offset: -1px;
  }

  .before {
    box-shadow: inset 0 2px var(--kit-accent);
  }

  .after {
    box-shadow: inset 0 -2px var(--kit-accent);
  }

  .into {
    outline: 1px solid var(--kit-accent);
    outline-offset: -1px;
  }
</style>
