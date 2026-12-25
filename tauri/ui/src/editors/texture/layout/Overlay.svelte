<!-- The cells of a sheet over its picture (`LayoutEditor.Overlay.cs`): click to select, drag to move, drag a corner to
     resize, or draw a new one. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { drag, t, tooltip, type DragMove } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { Changes } from '../../../bindings/contract'
  import type { CellInfo, CellRect, LayoutInfo, SheetInfo } from '../../../bindings/ed-texture/layouts'
  import { run, type Look, type TextureSettings } from '../ui/shared.svelte'
  import { aliasesOf, between, cellAt, cornersOf, isSame, resized, snapTo } from './shared.svelte'

  interface Props {
    layout: LayoutInfo
    sheet: SheetInfo
    zoom: number
    look: Look
    settings: TextureSettings
  }
  let { layout, sheet, zoom, look, settings }: Props = $props()

  const api = useProject()
  const view = useView()
  const isEditable = $derived(layout.problem === null)
  const snap = $derived(settings.values.TextureViewerLayout_Snap ?? 1)
  const { cells } = $derived(layout)

  /** What was clicked, until the answer is there. */
  let picked = $state.raw<{ of: LayoutInfo; cells: number[] }>()
  const selected = $derived(new Set(picked?.of === layout ? picked.cells : layout.selected))
  const chosen = $derived(cells.filter((cell) => selected.has(cell.id)))
  /** Their rectangle, when they all have the same. */
  const only = $derived(
    chosen[0] && chosen.every(({ rect }) => isSame(rect, chosen[0]!.rect)) ? chosen[0].rect : undefined,
  )

  function select(ids: number[]) {
    picked = { of: layout, cells: ids }
    run(api.call('texture/layout/select', { view: view.view, cells: ids }))
  }

  type Way = 'move' | 'draw' | 0 | 1 | 2 | 3
  interface Moved {
    way: Way
    cells: readonly CellInfo[]
    dx: number
    dy: number
    /** For a corner, and for a new cell. */
    rect?: CellRect
    /** The button was let go. It stays there until the answer comes. */
    after?: LayoutInfo
  }
  let moved = $state.raw<Moved>()
  const shown = $derived(moved && (!moved.after || moved.after === layout) ? moved : undefined)
  const placeOf = (cell: CellInfo): CellRect => {
    if (!shown || shown.way === 'draw' || !selected.has(cell.id)) return cell.rect
    return shown.rect ?? { ...cell.rect, x: cell.rect.x + shown.dx, y: cell.rect.y + shown.dy }
  }

  let element = $state<HTMLDivElement>()
  let hovered = $state<number>()
  const over = $derived(shown ? undefined : cells.find((cell) => cell.id === hovered))
  /** The corner under the pointer. */
  let corner = $state(-1)

  const at = (event: { clientX: number; clientY: number }) => {
    const box = element!.getBoundingClientRect()
    return { x: (event.clientX - box.left) / zoom, y: (event.clientY - box.top) / zoom }
  }
  const snapped = ({ x, y }: { x: number; y: number }) => ({ x: snapTo(x, snap), y: snapTo(y, snap) })
  const REACH = 8
  const cornerAt = ({ x, y }: { x: number; y: number }) =>
    isEditable && only
      ? cornersOf(only).findIndex(
          (place) => Math.abs(place.x - x) * zoom <= REACH && Math.abs(place.y - y) * zoom <= REACH,
        )
      : -1

  function point(event: PointerEvent) {
    const place = at(event)
    corner = cornerAt(place)
    hovered = cellAt(cells, place.x, place.y)?.id
  }

  let start = { x: 0, y: 0 }
  let going: Pick<Moved, 'way' | 'cells'> = { way: 'move', cells: [] }

  /** False for a click that nothing can be dragged with. */
  function press(event: PointerEvent): boolean {
    start = at(event)
    const corner = cornerAt(start)
    if (corner >= 0) {
      going = { way: corner as Way, cells: chosen }
      return true
    }
    if (isEditable && look.drawing) {
      going = { way: 'draw', cells: [] }
      return true
    }
    const cell = cellAt(cells, start.x, start.y)
    if (!cell) {
      if (!event.shiftKey && selected.size) select([])
      return false
    }
    const group = aliasesOf(cells, cell).map(({ id }) => id)
    if (event.shiftKey) {
      const others = [...selected].filter((id) => !group.includes(id))
      select(selected.has(cell.id) ? others : [...others, ...group])
      return false
    }
    if (!selected.has(cell.id)) select(group)
    going = { way: 'move', cells: chosen }
    return isEditable
  }

  function follow({ dx, dy, event }: DragMove): Moved {
    const { way } = going
    const now = at(event)
    if (way === 'move') return { ...going, dx: snapTo(dx / zoom, snap), dy: snapTo(dy / zoom, snap) }
    if (way === 'draw') return { ...going, dx: 0, dy: 0, rect: between(snapped(start), snapped(now)) }
    const { x, y } = snapped(now)
    return { ...going, dx: 0, dy: 0, rect: resized(going.cells[0]!.rect, way, x, y) }
  }

  async function drop(move: DragMove) {
    const done = follow(move)
    const { way, dx, dy, rect } = done
    const ids = done.cells.map(({ id }) => id)
    let change: Promise<Changes | null> | undefined
    if (way === 'move') {
      if (dx || dy) change = moveBy(ids, dx, dy)
    } else if (rect && way !== 'draw') {
      const change_ = { kind: 'Place' as const, rect }
      change = api.call('texture/layout/change', { view: view.view, cells: ids, change: change_ })
    } else if (rect?.width && rect.height) {
      change = api.call('texture/layout/draw', { view: view.view, rect })
    }
    if (!change) return void (moved = undefined)
    const mine = (moved = { ...done, after: layout })
    try {
      if ((await change) === null && moved === mine) moved = undefined
    } catch (error) {
      if (moved === mine) moved = undefined
      throw error
    }
  }
  const moveBy = (cells: number[], x: number, y: number) =>
    api.call('texture/layout/change', { view: view.view, cells, change: { kind: 'Move', x, y } })

  const dragging = drag({
    threshold: 3,
    start: press,
    move: (move) => (moved = follow(move)),
    end: (move) => run(drop(move)),
    cancel: () => (moved = undefined),
  })

  const arrows: Record<string, [number, number]> = {
    ArrowLeft: [-1, 0],
    ArrowRight: [1, 0],
    ArrowUp: [0, -1],
    ArrowDown: [0, 1],
  }
  /** Of the viewer, which has the focus. */
  export function onkeydown(event: KeyboardEvent) {
    if (event.ctrlKey || event.altKey || event.metaKey || !selected.size) return
    const arrow = arrows[event.key]
    if (event.key === 'Escape') select([])
    else if (isEditable && arrow) {
      const step = event.shiftKey ? 10 : 1
      run(moveBy([...selected], arrow[0] * step, arrow[1] * step))
    } else if (isEditable && event.key === 'Delete') run(api.call('texture/layout/delete', { view: view.view }))
    else return
    event.preventDefault()
    event.stopPropagation()
  }

  // One line for all of a colour: a sheet can have thousands of cells
  const outline = (isHalf: boolean) =>
    cells
      .filter((cell) => (cell.half ?? false) === isHalf && !selected.has(cell.id))
      .map(({ rect: { x, y, width, height } }) => `M${x} ${y}h${width}v${height}h${-width}z`)
      .join('')
  const showCells = $derived(settings.values.TextureViewerLayout_ShowCells ?? false)
  const normal = $derived(showCells ? outline(false) : '')
  const half = $derived(showCells ? outline(true) : '')
  const nameOf = ({ name }: CellInfo) => name.replace(/\.png$/i, '')
  const named = $derived(
    settings.values.TextureViewerLayout_ShowNames
      ? cells.filter(
          ({ id, rect }) =>
            (showCells || id === over?.id || selected.has(id)) && rect.width * zoom > 40 && rect.height * zoom > 14,
        )
      : [],
  )

  function about(cell: CellInfo): string {
    const { x, y, width, height } = cell.rect
    const others = aliasesOf(cells, cell).filter(({ id }) => id !== cell.id)
    const names = others.slice(0, 6).map(({ name }) => name)
    return [
      cell.name,
      `${x}, ${y}  ${width} x ${height}`,
      ...(cell.half ? [t('TEXVIEW_Layout_Half_Cell')] : []),
      ...(names.length ? [t('TEXVIEW_Layout_Aliases', names.join(', ')) + (others.length > 6 ? ' ...' : '')] : []),
    ].join('\n')
  }

  const cursor = $derived(
    corner >= 0
      ? corner % 2
        ? 'nesw-resize'
        : 'nwse-resize'
      : isEditable && look.drawing
        ? 'crosshair'
        : isEditable && hovered !== undefined && selected.has(hovered)
          ? 'move'
          : 'default',
  )
</script>

{#snippet box(rect: CellRect, kind: string)}
  <div
    class={['box', kind]}
    style:left="{rect.x * zoom}px"
    style:top="{rect.y * zoom}px"
    style:width="{rect.width * zoom}px"
    style:height="{rect.height * zoom}px"
  ></div>
{/snippet}

<!-- The Layout panel has a list of the same cells -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="overlay"
  bind:this={element}
  style:cursor
  onpointermove={point}
  onpointerleave={() => ((hovered = undefined), (corner = -1))}
  {@attach dragging}
>
  <svg viewBox="0 0 {sheet.width} {sheet.height}" preserveAspectRatio="none" aria-hidden="true">
    <path d={normal} />
    <path class="half" d={half} />
  </svg>
  {#if over}
    {const rect = $derived(over.rect)}
    <div
      class={['box', 'over', { selected: selected.has(over.id) }]}
      style:left="{rect.x * zoom}px"
      style:top="{rect.y * zoom}px"
      style:width="{rect.width * zoom}px"
      style:height="{rect.height * zoom}px"
      {@attach tooltip(about(over))}
    ></div>
  {/if}
  {#each chosen as cell (cell.id)}{@render box(placeOf(cell), 'selected')}{/each}
  {#each named as cell (cell.id)}
    {const rect = $derived(placeOf(cell))}
    <span
      class={['name', { half: cell.half, over: cell.id === over?.id, selected: selected.has(cell.id) }]}
      style:left="{rect.x * zoom + 2}px"
      style:top="{rect.y * zoom + 1}px"
      style:max-width="{rect.width * zoom - 2}px"
    >
      {nameOf(cell)}
    </span>
  {/each}
  {#if isEditable && only && chosen[0]}
    {#each cornersOf(placeOf(chosen[0])) as { x, y }, index (index)}
      <div class="corner" style:left="{x * zoom}px" style:top="{y * zoom}px"></div>
    {/each}
  {/if}
  {#if shown?.way === 'draw' && shown.rect}
    {const { x, y, width, height } = $derived(shown.rect)}
    {@render box(shown.rect, 'selected')}
    <span class="name selected" style:left="{(x + width) * zoom + 4}px" style:top="{(y + height) * zoom}px">
      {width} x {height}
    </span>
  {/if}
</div>

<style>
  .overlay {
    position: absolute;
    inset: 0;
    touch-action: none;
    user-select: none;
  }

  svg {
    position: absolute;
    width: 100%;
    height: 100%;
    fill: none;
    pointer-events: none;
    stroke: var(--ImGui_TextureEditor_Cell);
  }

  path {
    vector-effect: non-scaling-stroke;
  }

  path.half {
    stroke: var(--ImGui_TextureEditor_Cell_Half);
  }

  .box {
    position: absolute;
    pointer-events: none;
  }

  .over {
    outline: 2px solid var(--ImGui_TextureEditor_Cell_Hovered);
    outline-offset: -1px;
    /* For its tooltip */
    pointer-events: auto;
  }

  .selected {
    outline: 2px solid var(--ImGui_TextureEditor_Cell_Selected);
    outline-offset: -1px;
  }

  .corner {
    position: absolute;
    width: 6px;
    height: 6px;
    margin: -3px;
    background: var(--ImGui_TextureEditor_Cell_Selected);
    pointer-events: none;
  }

  .name {
    position: absolute;
    overflow: hidden;
    color: var(--ImGui_TextureEditor_Cell);
    outline: none;
    pointer-events: none;
    text-overflow: ellipsis;
    text-shadow: 0 0 2px #000;
    white-space: nowrap;
  }

  .name.half {
    color: var(--ImGui_TextureEditor_Cell_Half);
  }

  .name.over {
    color: var(--ImGui_TextureEditor_Cell_Hovered);
  }

  .name.selected {
    color: var(--ImGui_TextureEditor_Cell_Selected);
  }
</style>
