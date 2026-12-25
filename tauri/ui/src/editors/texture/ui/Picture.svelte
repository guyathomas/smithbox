<!-- A texture that can be larger than any canvas: the part on screen, in the mip level that fits the zoom
     (`TexDisplayViewport.cs`). What is given as `children` lies over the whole texture. -->
<script lang="ts">
  import { tick, type Snippet } from 'svelte'
  import { ApiError, useProject } from '$lib/api'
  import { ErrorPanel } from '$lib/kit'
  import type { TextureLevels } from '../../../bindings/ed-texture/pictures'
  import type { Look } from './shared.svelte'
  import { partOf, toPixel, zoomIn, zoomOut, type Part } from './zoom'

  interface Props {
    texture: number
    info: TextureLevels
    /** Goes up when the image may be another one. */
    version: number
    look: Look
    slice: number
    /** The pixel of the largest level under the pointer. */
    onpoint?: (pixel: { x: number; y: number } | undefined) => void
    label: string
    children?: Snippet<[number]>
    onkeydown?: (event: KeyboardEvent) => void
  }
  let { texture, info, version, look, slice, onpoint, label, children, onkeydown }: Props = $props()

  const api = useProject()
  const full = $derived(info.levels[0]!)
  const level = $derived(look.level !== undefined && look.level < info.levels.length ? look.level : null)

  let screen = $state<HTMLDivElement>()
  let canvas = $state<HTMLCanvasElement>()
  let width = $state(0)
  let height = $state(0)
  let left = $state(0)
  let top = $state(0)
  let error = $state.raw<ApiError>()
  /** Where what the canvas shows is, in pixels of the largest level. */
  let place = $state.raw<Part>()

  const wanted = $derived(
    width && height
      ? partOf({
          full,
          levels: info.levels.length,
          level,
          zoom: look.zoom,
          left,
          top,
          width,
          height,
          dpr: devicePixelRatio,
        })
      : undefined,
  )
  /** What makes the canvas another picture, even at the same place. */
  const about = $derived(`${texture}/${version}/${slice}`)

  let drawn: { about: string; part: Part } | undefined
  let round = 0
  let isBusy = false
  let next: (() => void) | undefined

  $effect(() => {
    const part = wanted
    const of = about
    if (!part) return
    // While scrolling, what is there often is enough
    if (drawn?.about === of && drawn.part.level === part.level && holds(drawn.part, part.shown)) return
    next = () => void load(of, part)
    if (!isBusy) next()
  })
  const holds = (outer: Part, { x, y, width, height }: Part['shown']) =>
    outer.x <= x && outer.y <= y && outer.x + outer.width >= x + width && outer.y + outer.height >= y + height

  /** One at a time: while the user scrolls only the last place counts. */
  async function load(of: string, part: Part) {
    next = undefined
    isBusy = true
    const mine = ++round
    const { x, y, width, height, level } = part
    try {
      const args = { texture, level, zoom: look.zoom, slice, x, y, width, height }
      const bytes = await api.startTask('texture/image/pixels', args).done
      if (mine === round && canvas) {
        draw(bytes, part)
        drawn = { about: of, part }
        error = undefined
      }
    } catch (reason) {
      const failure = ApiError.from(reason)
      if (mine === round && failure.code !== 'Cancelled') error = failure
    }
    isBusy = false
    const later = next as (() => void) | undefined
    if (canvas) later?.()
  }

  function draw(bytes: ArrayBuffer, part: Part) {
    const head = new DataView(bytes)
    const [level, x, y, columns, rows] = [0, 4, 8, 12, 16].map((at) => head.getUint32(at, true)) as [
      number,
      number,
      number,
      number,
      number,
    ]
    const size = info.levels[level]
    if (!size || !canvas) return
    canvas.width = columns
    canvas.height = rows
    canvas
      .getContext('2d')
      ?.putImageData(new ImageData(new Uint8ClampedArray(bytes, 20, columns * rows * 4), columns, rows), 0, 0)
    const [across, down] = [full.width / size.width, full.height / size.height]
    place = { ...part, x: x * across, y: y * down, width: columns * across, height: rows * down }
  }

  // Something else asks to see a part of it
  $effect(() => {
    const rect = look.reveal
    if (!rect || !screen || !width) return
    const middle = (at: number, length: number, room: number) => (at + length / 2) * look.zoom - room / 2
    screen.scrollTo(middle(rect.x, rect.width, width), middle(rect.y, rect.height, height))
    look.reveal = undefined
  })

  /** The place under the pointer stays where it is. */
  async function wheel(event: WheelEvent) {
    if (!event.ctrlKey && !event.metaKey) return
    event.preventDefault()
    if (!screen || !event.deltaY) return
    const box = screen.getBoundingClientRect()
    const [x, y] = [event.clientX - box.left, event.clientY - box.top]
    const old = look.zoom
    const zoom = event.deltaY < 0 ? zoomIn(old) : zoomOut(old)
    const [atX, atY] = [(screen.scrollLeft + x) / old, (screen.scrollTop + y) / old]
    look.zoom = zoom
    await tick()
    screen.scrollTo(atX * zoom - x, atY * zoom - y)
  }
  function scrolled() {
    if (screen) [left, top] = [screen.scrollLeft, screen.scrollTop]
  }
  const point = (event: PointerEvent) => {
    if (!screen) return
    const box = screen.getBoundingClientRect()
    const [x, y] = [event.clientX - box.left + screen.scrollLeft, event.clientY - box.top + screen.scrollTop]
    onpoint?.(toPixel(x, y, look.zoom, full))
  }
</script>

{#if error}<ErrorPanel {error} compact />{/if}
<!-- svelte-ignore a11y_no_noninteractive_tabindex: it scrolls with the keys -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions: and what lies over it has keys -->
<div
  class="screen"
  bind:this={screen}
  bind:clientWidth={width}
  bind:clientHeight={height}
  onscroll={scrolled}
  onwheel={wheel}
  {onkeydown}
  onpointermove={point}
  onpointerleave={() => onpoint?.(undefined)}
  role="region"
  aria-label={label}
  tabindex="0"
>
  <div class="texture" style:width="{full.width * look.zoom}px" style:height="{full.height * look.zoom}px">
    <canvas
      bind:this={canvas}
      class={{ pixels: look.zoom > 1, hidden: !place }}
      style:left="{(place?.x ?? 0) * look.zoom}px"
      style:top="{(place?.y ?? 0) * look.zoom}px"
      style:width="{(place?.width ?? 0) * look.zoom}px"
      style:height="{(place?.height ?? 0) * look.zoom}px"
    ></canvas>
    {@render children?.(look.zoom)}
  </div>
</div>

<style>
  .screen {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }

  /* Squares behind what is transparent */
  .texture {
    position: relative;
    overflow: hidden;
    background: repeating-conic-gradient(#3a3a3a 0% 25%, #2c2c2c 0% 50%) 0 0 / 1rem 1rem;
  }

  canvas {
    position: absolute;
  }

  .pixels {
    image-rendering: pixelated;
  }

  .hidden {
    visibility: hidden;
  }
</style>
