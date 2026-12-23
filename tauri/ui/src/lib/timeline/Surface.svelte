<!-- A canvas that is as sharp as the screen, also when it is scaled or the window moves to another one. -->
<script lang="ts" module>
  export interface Size {
    /** In pixels of the page. */
    width: number
    height: number
    /** Pixels of the screen in one of the page. */
    ratio: number
  }
</script>

<script lang="ts" generics="Scene">
  import { untrack } from 'svelte'

  interface Props {
    /** Painted again whenever this is another one. */
    scene: Scene
    paint: (context: CanvasRenderingContext2D, scene: Scene, size: Size) => void
  }

  let { scene, paint }: Props = $props()

  let canvas: HTMLCanvasElement
  /** In pixels of the screen. */
  let pixels = $state.raw<{ width: number; height: number; ratio: number }>()

  $effect(() => {
    const observer = new ResizeObserver(([entry]) => {
      const ratio = devicePixelRatio
      const { width, height } = entry!.contentRect
      const exact = entry!.devicePixelContentBoxSize?.[0]
      // Only the browser knows how it rounds. WebKit doesn't say, and Chromium is wrong when it only imitates a screen
      const pick = (exact: number | undefined, size: number) =>
        exact !== undefined && Math.abs(exact - size * ratio) < 2 ? exact : Math.round(size * ratio)
      pixels = { width: pick(exact?.inlineSize, width), height: pick(exact?.blockSize, height), ratio }
    })
    let screen: MediaQueryList | undefined
    /** Again for each screen: nothing is said when only the ratio changes. */
    const watch = () => {
      observer.disconnect()
      try {
        observer.observe(canvas, { box: 'device-pixel-content-box' })
      } catch {
        observer.observe(canvas)
      }
      screen?.removeEventListener('change', watch)
      screen = matchMedia(`(resolution: ${devicePixelRatio}dppx)`)
      screen.addEventListener('change', watch)
    }
    watch()
    return () => {
      observer.disconnect()
      screen?.removeEventListener('change', watch)
    }
  })

  // Not in the next frame of the screen: what moves with it, such as the names of the rows, are elements and move now
  $effect(() => {
    if (!pixels?.width || !pixels.height) return
    const { width, height, ratio } = pixels
    if (canvas.width !== width) canvas.width = width
    if (canvas.height !== height) canvas.height = height
    const context = canvas.getContext('2d', { alpha: false })
    if (!context) return
    context.setTransform(ratio, 0, 0, ratio, 0, 0)
    const now = scene
    untrack(() => paint(context, now, { width: width / ratio, height: height / ratio, ratio }))
  })
</script>

<canvas bind:this={canvas} aria-hidden="true"></canvas>

<style>
  canvas {
    display: block;
    width: 100%;
    height: 100%;
  }
</style>
