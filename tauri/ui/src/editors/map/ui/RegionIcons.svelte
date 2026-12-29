<!-- Matches the physical-pixel hit test in scene/icons.rs. The viewport owns the pointer. -->
<script lang="ts">
  import { onDestroy } from 'svelte'
  import { devicePixelRatio } from 'svelte/reactivity/window'
  import { useProject } from '$lib/api'
  import { ErrorPanel, type Color } from '$lib/kit'
  import { latest } from '$lib/kit/latest'
  import type { PictureInfo } from '$lib/viewport/canvas'
  import type { RegionIcon } from '../../../bindings/ed-map/scene'

  interface Props {
    viewport: number
    picture: PictureInfo
    color: Color
  }
  const { viewport, picture, color }: Props = $props()
  const api = useProject()
  const scale = $derived(Math.max(0.25, Math.min(8, devicePixelRatio.current ?? 1)))
  const width = $derived(picture.width / scale)
  const height = $derived(picture.height / scale)
  let canvas = $state<HTMLCanvasElement>()
  let icons = $state.raw<RegionIcon[]>([])
  let pointer = $state.raw<[number, number]>()
  let error = $state.raw<unknown>()
  let disposed = false

  const refresh = latest(async (id: number, factor: number) => {
    try {
      const next = await api.call('map/viewport/icons', { viewport: id, scale: factor })
      if (disposed) return
      icons = next
      error = undefined
    } catch (cause) {
      if (!disposed) error = cause
    }
  })
  $effect(() => {
    void picture.number
    refresh.call(viewport, scale)
  })
  onDestroy(() => {
    disposed = true
    refresh.clear()
  })

  function move(event: PointerEvent) {
    if (!canvas) return
    const rect = canvas.getBoundingClientRect()
    if (
      !rect.width ||
      !rect.height ||
      event.clientX < rect.left ||
      event.clientX >= rect.right ||
      event.clientY < rect.top ||
      event.clientY >= rect.bottom
    ) {
      pointer = undefined
      return
    }
    pointer = [((event.clientX - rect.left) * width) / rect.width, ((event.clientY - rect.top) * height) / rect.height]
  }
  const hovered = $derived.by(() => {
    if (!pointer) return
    const [x, y] = pointer
    for (let n = icons.length - 1; n >= 0; --n) {
      const icon = icons[n]!
      if (Math.hypot(icon.x * width - x, icon.y * height - y) <= 10.8) return icon
    }
  })

  $effect(() => {
    const ctx = canvas?.getContext('2d')
    if (!ctx) return
    ctx.setTransform(scale, 0, 0, scale, 0, 0)
    ctx.clearRect(0, 0, width, height)
    const ink = `rgb(${color.r * 255} ${color.g * 255} ${color.b * 255})`
    const shadow = 'rgb(0 0 0 / 90%)'
    ctx.lineWidth = 2
    const mark = (x: number, y: number, stroke: string) => {
      ctx.strokeStyle = stroke
      ctx.beginPath()
      for (const radius of [8, 5, 1.5]) {
        ctx.moveTo(x + radius, y)
        ctx.arc(x, y, radius, 0, Math.PI * 2)
      }
      ctx.stroke()
    }
    for (const icon of icons) {
      const x = icon.x * width
      const y = icon.y * height
      mark(x + 1, y + 1, shadow)
      mark(x, y, icon === hovered ? 'white' : ink)
    }
    if (hovered) {
      ctx.font = 'bold 13px sans-serif'
      const text = hovered.name
      const x = Math.max(2, Math.min(width - ctx.measureText(text).width - 2, hovered.x * width + 12))
      const y = Math.max(14, Math.min(height - 2, hovered.y * height + 5))
      ctx.fillStyle = shadow
      ctx.fillText(text, x + 1, y + 1)
      ctx.fillStyle = 'white'
      ctx.fillText(text, x, y)
    }
  })
</script>

<svelte:window onpointermove={move} onblur={() => (pointer = undefined)} />
<canvas bind:this={canvas} aria-hidden="true" width={picture.width} height={picture.height}></canvas>
{#if error}<ErrorPanel {error} compact onretry={() => refresh.call(viewport, scale)} />{/if}

<style>
  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
  }
</style>
