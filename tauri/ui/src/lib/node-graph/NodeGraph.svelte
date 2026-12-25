<!-- Nodes with links between them. The wheel zooms, dragging the background moves everything, and a link is made by dragging from a
     port to a node. The nodes stay where they are. Lengths are in rem. -->
<script lang="ts" generics="N extends GraphNode">
  import { untrack, type Snippet } from 'svelte'
  import { drag, pointAnchor, type DragMove } from '$lib/kit'
  import { place } from '$lib/kit/place'
  import { boundsOf, curve, isIn, LEAST, MOST, neighbour, type Box, type Point, type Shown } from './plane'
  import type { GraphHit, GraphLink, GraphNode } from './types'

  interface Props {
    label: string
    nodes: readonly N[]
    links: readonly GraphLink[]
    /** The id of a node or a link. */
    selected?: string
    /** With another text everything is new, and what is shown is chosen again: all if it fits, else `home`. */
    scene: string
    home?: string
    node: Snippet<[N]>
    tip?: (hit: GraphHit) => string | undefined
    onselect?: (hit: GraphHit | undefined) => void
    /** A double-click or Enter. */
    onopen?: (node: string) => void
    onconnect?: (port: string, node: string) => void
  }
  let { label, nodes, links, selected, scene, home, node, tip, onselect, onopen, onconnect }: Props = $props()

  const own = $props.id()
  let box = $state<HTMLElement>()
  let width = $state(0)
  let height = $state(0)
  /** The pixels of 100 rem. */
  let hundred = $state(0)
  let shown = $state.raw<Shown>({ x: 0, y: 0, zoom: 1 })
  const scale = $derived((hundred / 100) * shown.zoom)
  const bounds = $derived(boundsOf(nodes))

  const byId = $derived(new Map(nodes.map((node) => [node.id, node])))
  const ports = $derived(new Map(nodes.flatMap((node) => node.ports.map(({ id, y }) => [id, { node, y }] as const))))
  /** What of the plane is in the window. */
  const area = $derived<Box>(
    scale ? { x: -shown.x / scale, y: -shown.y / scale, width: width / scale, height: height / scale } : bounds,
  )
  const near = $derived(nodes.filter((node) => isIn(node, area)))

  const start = ({ node, y }: { node: N; y: number }): Point => ({ x: node.x + node.width, y: node.y + y })
  const end = (node: N): Point => ({ x: node.x, y: node.y + (node.into ?? 0) })
  const lines = $derived(
    links.flatMap((link) => {
      const [port, to] = [ports.get(link.from), byId.get(link.to)]
      if (!port || !to) return []
      const [from, into] = [start(port), end(to)]
      const isAround = port.node === to
      const around = { ...boundsOf([port.node, to]) }
      if (!isIn({ x: around.x - 3, y: around.y - 2, width: around.width + 6, height: around.height + 4 }, area))
        return []
      return [{ ...link, d: curve(from, into, isAround ? to : undefined) }]
    }),
  )

  const least = $derived(Math.min(LEAST, fitting()))
  const zoomTo = (zoom: number) => Math.min(Math.max(zoom, least), MOST)
  function fitting() {
    const unit = hundred / 100
    return Math.min(width / ((bounds.width + 2) * unit), height / ((bounds.height + 2) * unit), 1) || 1
  }
  function centre({ x, y, width: wide, height: high }: Box, zoom = shown.zoom) {
    const scale = (hundred / 100) * zoom
    shown = { zoom, x: width / 2 - (x + wide / 2) * scale, y: height / 2 - (y + high / 2) * scale }
  }

  /** Brings a node into the middle. */
  export function frame(id: string) {
    const node = byId.get(id)
    if (node) centre(node)
  }
  /** Shows everything, as small as that needs. */
  export function fit() {
    centre(bounds, fitting())
  }

  /** The least zoom at which a text can be read. */
  const READABLE = 0.6
  let seen: string | undefined
  $effect(() => {
    if (!width || !height || !hundred || !nodes.length || scene === seen) return
    seen = scene
    untrack(() => {
      const node = byId.get(home ?? '') ?? nodes[0]!
      if (fitting() >= READABLE) fit()
      else centre(node, 1)
    })
  })

  function hitOf(target: EventTarget | null): GraphHit | undefined {
    const element = target instanceof Element ? target.closest<HTMLElement | SVGElement>('[data-hit]') : null
    const { hit, id } = element?.dataset ?? {}
    return hit && id !== undefined ? { kind: hit as GraphHit['kind'], id } : undefined
  }

  /** The link that is being dragged, and what it would lead to. */
  let made = $state.raw<{ port: string; to: Point; node?: string }>()
  let moved: Shown | undefined
  const onPlane = (x: number, y: number): Point => {
    const { left, top } = box!.getBoundingClientRect()
    return { x: (x - left - shown.x) / scale, y: (y - top - shown.y) / scale }
  }
  function reach({ x, y }: DragMove) {
    const hit = hitOf(document.elementFromPoint(x, y))
    const node = hit?.kind === 'port' ? ports.get(hit.id)?.node : hit?.kind === 'node' ? byId.get(hit.id) : undefined
    made = { port: made!.port, to: onPlane(x, y), node: node?.into === undefined ? undefined : node.id }
  }
  // It isn't made again when a prop changes, which would break off the drag
  const dragging = drag({
    start: (event) => {
      const hit = hitOf(event.target)
      made = undefined
      moved = shown
      if (hit?.kind === 'port' && onconnect) made = { port: hit.id, to: onPlane(event.clientX, event.clientY) }
      hovered = undefined
    },
    move: (move) => {
      if (made) reach(move)
      else shown = { ...moved!, x: moved!.x + move.dx, y: moved!.y + move.dy }
    },
    end: (move) => {
      if (!made) return
      reach(move)
      const { port, node } = made
      made = undefined
      if (node !== undefined) onconnect?.(port, node)
    },
    cancel: () => {
      made = undefined
      shown = moved!
    },
  })

  function wheel(event: WheelEvent) {
    event.preventDefault()
    const { left, top } = box!.getBoundingClientRect()
    const at = { x: event.clientX - left, y: event.clientY - top }
    const zoom = zoomTo(shown.zoom * Math.exp(-event.deltaY * (event.deltaMode ? 0.05 : 0.0015)))
    const by = zoom / shown.zoom
    shown = { zoom, x: at.x - (at.x - shown.x) * by, y: at.y - (at.y - shown.y) * by }
    hovered = undefined
  }
  /** Listeners of the markup can't stop the page from scrolling. */
  function zooming(element: HTMLElement) {
    element.addEventListener('wheel', wheel, { passive: false })
    return () => element.removeEventListener('wheel', wheel)
  }

  function click(event: MouseEvent) {
    const hit = hitOf(event.target)
    onselect?.(hit?.kind === 'port' ? { kind: 'node', id: ports.get(hit.id)!.node.id } : hit)
  }
  function open(event: MouseEvent) {
    const hit = hitOf(event.target)
    if (hit?.kind === 'node') onopen?.(hit.id)
  }
  const ARROWS: Record<string, [number, number]> = {
    ArrowLeft: [-1, 0],
    ArrowRight: [1, 0],
    ArrowUp: [0, -1],
    ArrowDown: [0, 1],
  }
  function key(event: KeyboardEvent) {
    if (event.ctrlKey || event.altKey || event.metaKey || event.shiftKey) return
    const at = byId.get(selected ?? '')
    const arrow = ARROWS[event.key]
    if (arrow) {
      const next = at ? neighbour(nodes, at, ...arrow) : (byId.get(home ?? '') ?? nodes[0])
      if (next) {
        onselect?.({ kind: 'node', id: next.id })
        if (!isWhole(next)) centre(next)
      }
    } else if (event.key === 'Enter' && at) onopen?.(at.id)
    else if (event.key === '+' || event.key === '-') {
      const zoom = zoomTo(shown.zoom * (event.key === '+' ? 1.25 : 0.8))
      centre({ x: area.x + area.width / 2, y: area.y + area.height / 2, width: 0, height: 0 }, zoom)
    } else return
    event.preventDefault()
    event.stopPropagation()
  }
  const isWhole = ({ x, y, width, height }: Box) =>
    x >= area.x && y >= area.y && x + width <= area.x + area.width && y + height <= area.y + area.height

  let hovered = $state.raw<{ text: string; x: number; y: number }>()
  let last: string | undefined
  let timer: ReturnType<typeof setTimeout> | undefined
  function hover(event: PointerEvent) {
    const hit = event.buttons ? undefined : hitOf(event.target)
    const about = hit && `${hit.kind}/${hit.id}`
    if (about === last) return
    last = about
    hovered = undefined
    clearTimeout(timer)
    const { clientX: x, clientY: y } = event
    if (hit) {
      timer = setTimeout(() => {
        const text = tip?.(hit)
        if (text && last === about) hovered = { text, x, y }
      }, 400)
    }
  }
  function leave() {
    clearTimeout(timer)
    last = hovered = undefined
  }
  $effect(() => () => clearTimeout(timer))
  const popup =
    ({ x, y }: Point) =>
    (element: HTMLElement) => {
      element.showPopover()
      // Not below the pointer
      place(element, { ...pointAnchor(x, y), bottom: y + 14 }, 'below')
    }

  const all = $derived(nodes.map(({ x, y, width, height }) => `M${x} ${y}h${width}v${height}h${-width}z`).join(''))
  const isPart = $derived(!isWhole(bounds))
  let map = $state<SVGSVGElement>()
  function jump(event: PointerEvent) {
    if (event.buttons !== 1) return
    const at = new DOMPoint(event.clientX, event.clientY).matrixTransform(map!.getScreenCTM()!.inverse())
    centre({ x: at.x, y: at.y, width: 0, height: 0 })
  }
</script>

<div class="unit" bind:clientWidth={hundred}></div>
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  bind:this={box}
  bind:clientWidth={width}
  bind:clientHeight={height}
  class="graph"
  role="listbox"
  tabindex="0"
  aria-label={label}
  aria-activedescendant={selected !== undefined && byId.has(selected) ? `${own}-${selected}` : undefined}
  onclick={click}
  ondblclick={open}
  onkeydown={key}
  onpointermove={hover}
  onpointerleave={leave}
  onpointerdown={leave}
  {@attach dragging}
  {@attach zooming}
>
  <div class="plane" style:transform={`translate(${shown.x}px, ${shown.y}px) scale(${shown.zoom})`}>
    <svg class="links" viewBox="0 0 1 1" aria-hidden="true">
      {#each lines as { id, d, color } (id)}
        <path class={['line', { selected: id === selected }]} {d} style:stroke={id === selected ? undefined : color} />
        <path class="hit" data-hit="link" data-id={id} {d} />
      {/each}
      {#if made && ports.has(made.port)}
        <path class="line selected" d={curve(start(ports.get(made.port)!), made.to)} />
      {/if}
    </svg>
    {#each near as one (one.id)}
      <div
        id={`${own}-${one.id}`}
        class={['node', { selected: one.id === selected, target: one.id === made?.node }]}
        role="option"
        aria-label={one.label}
        aria-selected={one.id === selected}
        data-hit="node"
        data-id={one.id}
        style:left={`${one.x}rem`}
        style:top={`${one.y}rem`}
        style:width={`${one.width}rem`}
        style:height={`${one.height}rem`}
      >
        {@render node(one)}
        {#if one.into !== undefined}<span class="into" style:top={`${one.into}rem`}></span>{/if}
        {#each one.ports as port (port.id)}
          <span class="port" data-hit="port" data-id={port.id} style:top={`${port.y}rem`}></span>
        {/each}
      </div>
    {/each}
  </div>
  {#if isPart}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <svg
      bind:this={map}
      class="map"
      viewBox={`${bounds.x - 1} ${bounds.y - 1} ${bounds.width + 2} ${bounds.height + 2}`}
      aria-hidden="true"
      onpointerdown={(event) => {
        event.stopPropagation()
        jump(event)
      }}
      onpointermove={jump}
      onclick={(event) => event.stopPropagation()}
    >
      <path class="all" d={all} />
      <rect class="area" x={area.x} y={area.y} width={area.width} height={area.height} />
    </svg>
  {/if}
  {#if hovered}
    {#key hovered}
      <div class="kit-popup tip" role="tooltip" popover="manual" {@attach popup(hovered)}>{hovered.text}</div>
    {/key}
  {/if}
</div>

<style>
  .unit {
    position: absolute;
    width: 100rem;
    height: 0;
    visibility: hidden;
  }

  .graph {
    position: relative;
    flex: 1 1 0;
    min-height: 0;
    overflow: hidden;
    cursor: grab;
    touch-action: none;
    user-select: none;
  }

  .graph:active {
    cursor: grabbing;
  }

  .graph:focus-visible {
    outline: 1px solid var(--kit-accent);
    outline-offset: -1px;
  }

  .plane {
    position: absolute;
    top: 0;
    left: 0;
    width: 0;
    height: 0;
    transform-origin: 0 0;
  }

  /* One unit of the drawing is 1 rem */
  .links {
    position: absolute;
    width: 1rem;
    height: 1rem;
    overflow: visible;
    pointer-events: none;
  }

  .line {
    fill: none;
    stroke: var(--kit-muted);
    stroke-width: 0.12;
  }

  .line.selected {
    stroke: var(--kit-accent);
    stroke-width: 0.22;
  }

  .hit {
    fill: none;
    stroke: transparent;
    stroke-width: 0.8;
    pointer-events: stroke;
    cursor: pointer;
  }

  .hit:hover {
    stroke: color-mix(in srgb, var(--kit-accent) 35%, transparent);
  }

  .node {
    position: absolute;
    border: 1px solid var(--kit-line);
    /* The links go behind it */
    background: var(--ImGui_ChildBg);
    cursor: default;
  }

  .node.selected {
    outline: 2px solid var(--kit-accent);
  }

  .node.target {
    outline: 2px dashed var(--kit-accent);
  }

  .into,
  .port {
    position: absolute;
    width: 0.7rem;
    height: 0.7rem;
    border: 1px solid var(--kit-text);
    border-radius: 50%;
    background: var(--kit-muted);
    translate: -50% -50%;
  }

  .into {
    left: 0;
    pointer-events: none;
  }

  .port {
    left: 100%;
    cursor: crosshair;
  }

  /* Larger to the pointer than it looks */
  .port::after {
    position: absolute;
    inset: -0.35rem;
    content: '';
  }

  .port:hover {
    background: var(--kit-accent);
  }

  .map {
    position: absolute;
    right: 0.5rem;
    bottom: 0.5rem;
    width: 20%;
    max-width: 14rem;
    height: 18%;
    border: 1px solid var(--kit-line);
    background: color-mix(in srgb, var(--ImGui_ChildBg) 85%, transparent);
    cursor: pointer;
  }

  .all {
    fill: var(--kit-muted);
  }

  .area {
    fill: color-mix(in srgb, var(--kit-accent) 20%, transparent);
    stroke: var(--kit-accent);
    stroke-width: 1px;
    vector-effect: non-scaling-stroke;
  }

  .tip {
    max-width: 57rem;
    padding: 0.3rem 0.5rem;
    white-space: pre-wrap;
    pointer-events: none;
  }
</style>
