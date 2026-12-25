<!-- A curve over the time. Its keys can be dragged; a double-click adds one, the wheel zooms, and the right button moves
     what is shown. -->
<script lang="ts">
  import { drag, t, type DragMove } from '$lib/kit'
  import type { FxCurveEdit, ShownFxCurve } from '../../../bindings/ed-fx/ui_tree'
  import { areaOf, colors, moved, names, rounded, ticks, zoomed, type Area } from './graph'

  interface Props {
    curve: ShownFxCurve
    /** The component whose keys are listed. */
    component: number
    onedit: (edit: FxCurveEdit) => void
    onlive: (edit: FxCurveEdit) => void
    oncancel: () => void
  }
  let { curve, component, onedit, onlive, oncancel }: Props = $props()

  let width = $state(0)
  let height = $state(0)
  const left = 48
  const bottom = 20
  const inner = $derived({ width: Math.max(width - left, 1), height: Math.max(height - bottom, 1) })

  /** Where the user zoomed or moved to. */
  let chosen = $state.raw<Area>()
  interface Held {
    component: number
    key: number
    position: number
    value: number
    /** What was shown when the drag began. The keys can change places meanwhile. */
    area: Area
    keys: Key[]
  }
  let held = $state.raw<Held>()
  const area = $derived(held?.area ?? chosen ?? areaOf(curve))
  const x = (time: number) => left + ((time - area.time.low) / (area.time.high - area.time.low)) * inner.width
  const y = (value: number) => ((area.value.high - value) / (area.value.high - area.value.low)) * inner.height
  const timeAt = (x: number) => area.time.low + ((x - left) / inner.width) * (area.time.high - area.time.low)
  const valueAt = (y: number) => area.value.high - (y / inner.height) * (area.value.high - area.value.low)

  const timeOf = (index: number, count: number) => (curve.graph.span * index) / Math.max(count - 1, 1)
  const points = (values: readonly number[]) =>
    values.map((value, index) => `${x(timeOf(index, values.length)).toFixed(1)},${y(value).toFixed(1)}`)
  const texts = $derived(names(curve.isColor))
  const isAlone = $derived(curve.graph.lines.length === 1)

  const lists = $derived(curve.curve.componentKeys)
  interface Key {
    component: number
    index: number
    position: number
    value: number
  }
  const known = $derived.by((): Key[] => {
    if (curve.curve.function === 'Constant') return []
    if (lists)
      return (lists[component] ?? []).map(({ position, value: [value = 0] }, index) => ({
        component,
        index,
        position,
        value,
      }))
    return curve.curve.keys.flatMap(({ position, value }, index) =>
      value.map((value, component) => ({ component, index, position, value })),
    )
  })
  const keys = $derived(held?.keys ?? known)

  /** It isn't made again when the curve changes, which would break off the drag. */
  function dragKey(component: number, key: number) {
    const to = ({ dx, dy }: DragMove) => {
      const { time, value: values } = held!.area
      const start = held!.keys.find((known) => known.component === component && known.index === key)!
      const at = start.position + (dx / inner.width) * (time.high - time.low)
      return {
        position: rounded(Math.max(at, 0), time, inner.width),
        value: rounded(start.value - (dy / inner.height) * (values.high - values.low), values, inner.height),
      }
    }
    return drag({
      threshold: 2,
      start: () => {
        const start = known.find((known) => known.component === component && known.index === key)
        if (start) held = { component, key, position: start.position, value: start.value, area, keys: known }
        return !!start
      },
      move: (move) => {
        held = { ...held!, ...to(move) }
        onlive({ kind: 'drag', component, key, ...to(move) })
      },
      end: (move) => {
        const edit: FxCurveEdit = { kind: 'drag', component, key, ...to(move) }
        held = undefined
        onedit(edit)
      },
      cancel: () => {
        held = undefined
        oncancel()
      },
    })
  }

  let svg = $state<SVGSVGElement>()
  function placeOf(event: MouseEvent) {
    const box = svg!.getBoundingClientRect()
    return { x: event.clientX - box.left, y: event.clientY - box.top }
  }
  function add(event: MouseEvent) {
    if (curve.curve.function === 'Constant' || (event.target as Element).matches('circle')) return
    const position = rounded(Math.max(timeAt(placeOf(event).x), 0), area.time, inner.width)
    onedit({ kind: 'addKey', component, position })
  }
  function zoom(event: WheelEvent) {
    event.preventDefault()
    const at = placeOf(event)
    const factor = event.deltaY > 0 ? 1.15 : 1 / 1.15
    chosen = {
      // On an axis only that one
      time: at.y > inner.height || at.x > left ? zoomed(area.time, timeAt(at.x), at.x < left ? 1 : factor) : area.time,
      value: at.y > inner.height ? area.value : zoomed(area.value, valueAt(at.y), factor),
    }
  }
  function pan(event: PointerEvent) {
    if (event.button !== 2) return
    const from = placeOf(event)
    const start = area
    svg!.setPointerCapture(event.pointerId)
    const move = (event: PointerEvent) => {
      const at = placeOf(event)
      const { time, value } = start
      chosen = {
        time: moved(time, ((from.x - at.x) / inner.width) * (time.high - time.low)),
        value: moved(value, ((at.y - from.y) / inner.height) * (value.high - value.low)),
      }
    }
    svg!.addEventListener('pointermove', move)
    svg!.addEventListener('lostpointercapture', () => svg?.removeEventListener('pointermove', move), { once: true })
  }

  /** Shows the whole curve again. */
  export function fit() {
    chosen = undefined
  }
</script>

<figure>
  <div class="plot" bind:clientWidth={width} bind:clientHeight={height}>
    <svg
      bind:this={svg}
      {width}
      {height}
      role="img"
      aria-label={t('FX_CurveEditor_Graph_Header')}
      ondblclick={add}
      onwheel={zoom}
      onpointerdown={pan}
      oncontextmenu={(event) => event.preventDefault()}
    >
      <clipPath id="fx-curve-plot-{curve.action}-{curve.value}">
        <rect x={left} y="0" width={inner.width} height={inner.height} />
      </clipPath>
      {#each ticks(area.time, inner.width / 80) as time (time)}
        <line class="grid" x1={x(time)} x2={x(time)} y1="0" y2={inner.height} />
        <text x={x(time)} y={inner.height + 14} text-anchor="middle">{time}</text>
      {/each}
      {#each ticks(area.value, inner.height / 35) as value (value)}
        <line class="grid" x1={left} x2={width} y1={y(value)} y2={y(value)} />
        <text x={left - 5} y={y(value) + 4} text-anchor="end">{value}</text>
      {/each}
      <g clip-path="url(#fx-curve-plot-{curve.action}-{curve.value})">
        {#each curve.graph.bands as { component, low, high }, index (index)}
          <polygon points={[...points(low), ...points(high).reverse()].join(' ')} fill={colors[component]} />
        {/each}
        {#each curve.graph.lines as line, index (index)}
          <polyline points={points(line).join(' ')} stroke={colors[index]} />
        {/each}
        {#each keys as { component: own, index, position, value } (`${own} ${index}`)}
          {const isHeld = $derived(held?.component === own && held.key === index)}
          <circle
            class={{ current: own === component, held: isHeld }}
            data-key={`${own} ${index}`}
            cx={x(isHeld ? held!.position : position)}
            cy={y(isHeld ? held!.value : value)}
            r="5"
            {@attach dragKey(own, index)}
          />
        {/each}
      </g>
    </svg>
  </div>
  <figcaption>
    <span>{t('FX_CurveEditor_Graph_Time')}</span>
    {#each curve.graph.lines as _, index (index)}
      <span class="name" style:--color={colors[index]}>
        {isAlone ? t('FX_CurveEditor_Graph_Value') : texts[index]}
      </span>
    {/each}
    {#each new Set(curve.graph.bands.map(({ name }) => name)) as name (name)}<span>{name}</span>{/each}
  </figcaption>
</figure>

<style>
  figure {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 12rem;
    margin: 0;
  }

  .plot {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }

  svg {
    position: absolute;
    inset: 0;
    touch-action: none;
  }

  .grid {
    stroke: var(--kit-line);
  }

  text {
    fill: var(--kit-muted);
    font-size: 0.75rem;
  }

  polyline {
    fill: none;
    stroke-width: 1.75;
  }

  polygon {
    opacity: 0.2;
  }

  circle {
    fill: var(--kit-muted);
    stroke: var(--kit-text);
    cursor: move;
  }

  .current {
    fill: #ffd933;
    stroke: #333;
  }

  .held {
    stroke-width: 2;
  }

  figcaption {
    display: flex;
    flex-wrap: wrap;
    gap: 0.1rem 0.8rem;
    padding-left: 3rem;
    color: var(--kit-muted);
    font-size: var(--kit-small);
  }

  .name::before {
    display: inline-block;
    width: 0.6rem;
    height: 0.2rem;
    margin-right: 0.3rem;
    background: var(--color);
    content: '';
    vertical-align: middle;
  }
</style>
