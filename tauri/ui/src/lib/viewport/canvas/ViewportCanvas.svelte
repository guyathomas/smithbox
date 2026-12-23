<!--
  Shows a viewport and hands on what the user does there. Rust draws it: `sb_render::presenter`.
  The parent gives the size. `onpicture` is for what lies over the picture and has to fit it, such as labels.
-->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import type { ViewportId } from '../../../bindings/sb-render/presenter'
  import { ViewportClient } from './client'
  import { listen } from './input'
  import { createPainter, type Painter } from './painter'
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

  const { viewport, onpicture, onended, lock, children }: Props = $props()

  /** A canvas that lost WebGL for good can't be painted in another way, so a new one takes its place. */
  let webgl = $state(true)
  /** How long WebGL has to come back, in milliseconds. */
  const PATIENCE = 2000

  function show(canvas: HTMLCanvasElement) {
    let painter: Painter = createPainter(canvas, { webgl })
    let size: [number, number] = [0, 0]
    let last: Picture | undefined
    let timer: ReturnType<typeof setTimeout> | undefined

    const client = new ViewportClient({
      viewport,
      paint(picture) {
        last = picture
        painter.paint(picture, size)
        onpicture?.(picture)
      },
      ended: () => onended?.(),
    })

    const observer = new ResizeObserver(([entry]) => {
      const exact = entry!.devicePixelContentBoxSize?.[0]
      const box = entry!.contentRect
      size = exact
        ? [exact.inlineSize, exact.blockSize]
        : [Math.round(box.width * devicePixelRatio), Math.round(box.height * devicePixelRatio)]
      client.resize(...size)
    })
    try {
      observer.observe(canvas, { box: 'device-pixel-content-box' })
    } catch {
      // WebKit doesn't have it
      observer.observe(canvas)
    }

    const lost = (event: Event) => {
      // Without this it never comes back
      event.preventDefault()
      timer = setTimeout(() => (webgl = false), PATIENCE)
    }
    const restored = () => {
      clearTimeout(timer)
      if (last) painter.paint(last, size)
    }
    canvas.addEventListener('webglcontextlost', lost)
    canvas.addEventListener('webglcontextrestored', restored)
    const stop = listen(canvas, { add: (event) => client.add(event), lock })

    return () => {
      clearTimeout(timer)
      stop()
      observer.disconnect()
      client.close()
      canvas.removeEventListener('webglcontextlost', lost)
      canvas.removeEventListener('webglcontextrestored', restored)
    }
  }
</script>

<div>
  {#key [viewport, webgl]}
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
