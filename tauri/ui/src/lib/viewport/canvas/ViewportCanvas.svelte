<!--
  Shows a viewport and hands on what the user does there. Rust draws it: `sb_render::presenter`.
  The parent gives the size. `onpicture` is for what lies over the picture and has to fit it, such as labels.
-->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import type { ViewportId } from '../../../bindings/sb-render/presenter'
  import { ViewportClient } from './client'
  import { listen } from './input'
  import { createPainter } from './painter'
  import type { Picture, PictureInfo } from './picture'

  interface Props {
    viewport: ViewportId
    onpicture?: (picture: PictureInfo) => void
    /** The viewport was closed, or can't be reached. */
    onended?: () => void
    /** Buttons that look around while they are held: 0 is the left one, 1 the middle one, 2 the right one. */
    lock?: readonly number[]
    /** What lies over the picture. */
    children?: Snippet
  }

  const { viewport: given, onpicture, onended, lock, children }: Props = $props()
  /** Whatever else changes in the object that the parent takes it from, the canvas stays. */
  const viewport = $derived(given)

  /** A canvas that lost WebGL for good can't be painted in another way, so a new one takes its place. */
  let webgl = $state(true)
  /** How long WebGL has to come back, in milliseconds. */
  const PATIENCE = 2000

  function show(canvas: HTMLCanvasElement) {
    const painter = createPainter(canvas, { webgl })
    const stop = new AbortController()
    let size: [number, number] = [0, 0]
    let last: Picture | undefined
    let timer: ReturnType<typeof setTimeout> | undefined
    let hidden: number | undefined

    const client = new ViewportClient({
      viewport,
      paint(picture) {
        last = picture
        paint()
        if (!isVisible()) rest()
        onpicture?.(picture)
      },
      ended: () => onended?.(),
    })

    function paint() {
      // Without a size the canvas would lose what it shows
      if (last && size[0] && size[1]) painter.paint(last, size)
    }

    const isVisible = () => canvas.checkVisibility({ visibilityProperty: true })

    /** Behind another tab of the dock it keeps its size, so nobody says that it can't be seen. */
    function rest() {
      if (hidden !== undefined) return
      client.resize(0, 0)
      const look = () => {
        hidden = isVisible() ? undefined : requestAnimationFrame(look)
        if (hidden === undefined) client.resize(...size)
      }
      hidden = requestAnimationFrame(look)
    }

    function resize(width: number, height: number) {
      size = [width, height]
      if (hidden === undefined) client.resize(width, height)
      // Until the next picture comes. In WebKit the canvas is also empty after it was taken out of the page
      paint()
    }

    const observer = new ResizeObserver(([entry]) => {
      const exact = entry!.devicePixelContentBoxSize?.[0]
      if (exact) resize(exact.inlineSize, exact.blockSize)
      else measure()
    })
    function measure() {
      const [width, height] = [canvas.clientWidth, canvas.clientHeight]
      resize(Math.round(width * devicePixelRatio), Math.round(height * devicePixelRatio))
    }
    /** Without the exact size nothing tells either that the window went to a screen with another scale. */
    function watchScale() {
      const scale = matchMedia(`(resolution: ${devicePixelRatio}dppx)`)
      const change = () => {
        measure()
        watchScale()
      }
      scale.addEventListener('change', change, { once: true, signal: stop.signal })
    }
    try {
      observer.observe(canvas, { box: 'device-pixel-content-box' })
    } catch {
      // WebKit doesn't have it
      observer.observe(canvas)
      watchScale()
    }

    const lost = (event: Event) => {
      // Without this it never comes back
      event.preventDefault()
      timer = setTimeout(() => (webgl = false), PATIENCE)
    }
    const restored = () => {
      clearTimeout(timer)
      paint()
    }
    canvas.addEventListener('webglcontextlost', lost, { signal: stop.signal })
    canvas.addEventListener('webglcontextrestored', restored, { signal: stop.signal })
    const stopListening = listen(canvas, { add: (event) => client.add(event), lock: () => lock ?? [] })

    return () => {
      clearTimeout(timer)
      if (hidden !== undefined) cancelAnimationFrame(hidden)
      stopListening()
      stop.abort()
      observer.disconnect()
      client.close()
      painter.close()
    }
  }
</script>

<div>
  {#key `${viewport} ${webgl}`}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <canvas tabindex="0" {@attach show}></canvas>
  {/key}
  {@render children?.()}
</div>

<style>
  div {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
  }

  canvas {
    display: block;
    width: 100%;
    height: 100%;
    outline: none;
    touch-action: none;
  }
</style>
