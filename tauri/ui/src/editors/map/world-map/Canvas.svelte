<!-- The image of the world map, with the maps or the map information over it (`WorldMapTool.DisplayCanvas`). -->
<script lang="ts">
  import { onDestroy, untrack, type Snippet } from 'svelte'
  import { useProject } from '$lib/api'
  import Surface, { type Size } from '$lib/timeline/Surface.svelte'
  import type { WorldMapImage } from '../../../bindings/ed-maptools/world_map'
  import { centered, firstZoom, inSight, onImage, zoomed, type Camera, type Point } from './geometry'
  import { Squares } from './squares.svelte'
  import type { WorldMapState } from './state.svelte'

  interface Props {
    label: string
    form: WorldMapState
    image: WorldMapImage | undefined
    /** What lies over it, in pixels of the page. It is drawn again whenever this is another function. */
    over: (context: CanvasRenderingContext2D, camera: Camera) => void
    /** Whether a press of a button moves the image. */
    isDrag: (event: PointerEvent) => boolean
    /** Another press. True: `onmove` and `onup` get what follows. */
    ondown: (at: Point, event: PointerEvent) => boolean
    onmove: (points: Point[]) => void
    onup: () => void
    /** The place on the image under the pointer. Undefined beside it, and while the image moves. */
    onhover: (at: Point | undefined) => void
    /** Beside the pointer. */
    tip?: Snippet
    children?: Snippet
  }
  let { label, form, image, over, isDrag, ondown, onmove, onup, onhover, tip, children }: Props = $props()

  const squares = new Squares(useProject())
  onDestroy(() => squares.close())
  let box = $state<HTMLDivElement>()
  let width = $state(0)
  let height = $state(0)
  let pointer = $state.raw<Point>()
  let held: { button: number; what: 'image' | 'stroke'; at: Point } | undefined

  // In the middle at first, and after another image was chosen
  $effect(() => {
    if (form.camera || !image || !width || !height) return
    form.zoom ??= firstZoom(image.size)
    form.camera = centered(image.size, form.zoom, { width, height })
  })

  function move(camera: Camera) {
    if (!image) return
    form.camera = inSight(camera, image.size, { width, height })
    form.zoom = camera.zoom
  }

  const place = (event: MouseEvent): Point => {
    const { left, top } = box!.getBoundingClientRect()
    return [event.clientX - left, event.clientY - top]
  }
  function hover(at: Point | undefined) {
    pointer = at
    if (!at || !form.camera || !image || held?.what === 'image') return onhover(undefined)
    const [x, y] = onImage(form.camera, at)
    onhover(x >= 0 && y >= 0 && x < image.size && y < image.size ? [x, y] : undefined)
  }

  function down(event: PointerEvent) {
    box?.focus({ preventScroll: true })
    if (held || !form.camera || !image) return
    event.preventDefault()
    const at = place(event)
    const [x, y] = onImage(form.camera, at)
    const isOnImage = x >= 0 && y >= 0 && x < image.size && y < image.size
    if (isDrag(event)) held = { button: event.button, what: 'image', at }
    else if (isOnImage && ondown([x, y], event)) held = { button: event.button, what: 'stroke', at }
    if (held) {
      box?.setPointerCapture(event.pointerId)
      if (held.what === 'image') onhover(undefined)
    }
  }
  function moved(event: PointerEvent) {
    const at = place(event)
    if (held && !(event.buttons & [1, 4, 2, 8, 16][held.button]!)) return up(event)
    if (held?.what === 'image' && form.camera) {
      const { x, y, zoom } = form.camera
      move({ x: x + at[0] - held.at[0], y: y + at[1] - held.at[1], zoom })
      held.at = at
    } else if (held && form.camera) {
      const camera = form.camera
      const events = event.getCoalescedEvents()
      onmove((events.length ? events : [event]).map((event) => onImage(camera, place(event))))
    }
    hover(at)
  }
  function up(event: PointerEvent) {
    if (held?.what === 'stroke') onup()
    held = undefined
    hover(place(event))
  }
  function cancel() {
    if (held?.what === 'stroke') onup()
    held = undefined
    hover(undefined)
  }
  function wheel(event: WheelEvent) {
    event.preventDefault()
    if (!event.deltaY || !form.camera) return
    move(zoomed(form.camera, event.deltaY < 0 ? 1 : -1, place(event)))
    hover(place(event))
  }

  const scene = $derived({ image, camera: form.camera, over, version: squares.version, label })
  function paint(context: CanvasRenderingContext2D, now: typeof scene, size: Size) {
    context.fillStyle = getComputedStyle(box!).backgroundColor
    context.fillRect(0, 0, size.width, size.height)
    if (!now.image || !now.camera) return
    context.imageSmoothingEnabled = true
    untrack(() => squares.draw(context, now.image!, now.camera!, size, size.ratio))
    now.over(context, now.camera)
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex: its shortcuts need the focus -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions: it is used with the mouse, as in every program with a map -->
<div
  class="screen"
  bind:this={box}
  bind:clientWidth={width}
  bind:clientHeight={height}
  role="application"
  aria-label={label}
  tabindex="0"
  onpointerdown={down}
  onpointermove={moved}
  onpointerup={up}
  onpointercancel={cancel}
  onpointerleave={() => held || hover(undefined)}
  onwheel={wheel}
  oncontextmenu={(event) => event.preventDefault()}
>
  <Surface {scene} {paint} />
  {#if squares.error}<p class="note error">{squares.error.message}</p>{/if}
  {@render children?.()}
  {#if tip && pointer}
    <div
      class="tip"
      role="tooltip"
      style:left={pointer[0] < width / 2 ? `${pointer[0] + 16}px` : undefined}
      style:right={pointer[0] < width / 2 ? undefined : `${width - pointer[0] + 8}px`}
      style:top={pointer[1] < height / 2 ? `${pointer[1] + 16}px` : undefined}
      style:bottom={pointer[1] < height / 2 ? undefined : `${height - pointer[1] + 8}px`}
    >
      {@render tip()}
    </div>
  {/if}
</div>

<style>
  .screen {
    position: relative;
    flex: 1;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    background: var(--ImGui_ChildBg);
    touch-action: none;
    user-select: none;
  }

  .note {
    position: absolute;
    inset: auto 0.75rem 0.75rem;
    margin: 0;
  }

  .error {
    color: var(--kit-error);
  }

  .tip {
    position: absolute;
    max-width: 24rem;
    padding: 0.35rem 0.6rem;
    border: 1px solid var(--kit-line);
    background: var(--ImGui_ChildBg);
    pointer-events: none;
    white-space: pre-wrap;
  }
</style>
