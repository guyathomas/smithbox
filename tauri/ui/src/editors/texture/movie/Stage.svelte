<!-- The stage of a movie (`MovieView.Canvas.cs`): a click selects an instance, and a drag moves it. -->
<script lang="ts">
  import { IconButton, Menu, t, Toolbar, tooltip, type MenuItem } from '$lib/kit'
  import { action } from '../ui/menus'
  import { report } from '$lib/shell'
  import Transfers from '../ui/Transfers.svelte'
  import { draw } from './draw'
  import Frames from './Frames.svelte'
  import MovieAnswer from './MovieAnswer.svelte'
  import {
    drawOrder,
    fit,
    hiddenOf,
    isIn,
    namedOrSelf,
    namePath,
    pick,
    shifts,
    zoomAt,
    type Camera,
    type Point,
    type Scene,
    type SceneNode,
  } from './scene'
  import { useImagesVersion, useMovie } from './shared.svelte'

  const movie = useMovie()
  const { api, shared, look } = movie
  const imagesVersion = useImagesVersion()
  const scene = $derived(movie.scene)
  const selected = $derived(movie.selected)

  let box = $state<HTMLDivElement>()
  let canvas = $state<HTMLCanvasElement>()
  let width = $state(0)
  let height = $state(0)
  /** Of the screen, under the pointer. */
  let pointer = $state.raw<Point>()
  let isSpace = false

  const camera = $derived<Camera>(
    look.camera ?? (scene && width ? fit(scene.stage, width, height) : { x: 0, y: 0, zoom: 0.5 }),
  )
  const toStage = ({ x, y }: Point): Point => ({ x: (x - camera.x) / camera.zoom, y: (y - camera.y) / camera.zoom })

  const order = $derived(scene ? drawOrder(scene, hiddenOf(scene, look.hidden)) : [])

  /** What the button that is down does. */
  type Press =
    | { kind: 'pan'; id: number; from: Point; camera: Camera }
    | { kind: 'move'; id: number; from: Point; node: SceneNode; isDragging: boolean }
  let press = $state.raw<Press>()
  /** The way of what is dragged, which is shown until the scene is the new one. */
  let moved = $state.raw<{ scene: Scene; node: SceneNode; by: Point }>()
  const shift = $derived(moved && moved.scene === scene ? shifts(scene, moved.node, moved.by) : undefined)

  const hovered = $derived(scene && pointer && !press ? pick(order, toStage(pointer)) : undefined)
  const about = $derived.by(() => {
    if (!hovered) return ''
    const named = namedOrSelf(hovered)
    return named === hovered ? namePath(hovered) : `${namePath(named)}\n  ${hovered.label}`
  })

  $effect(() => {
    if (!canvas || !scene || !width || !height) return
    const context = canvas.getContext('2d')
    if (!context) return
    const dpr = devicePixelRatio
    const [columns, rows] = [Math.round(width * dpr), Math.round(height * dpr)]
    if (canvas.width !== columns) canvas.width = columns
    if (canvas.height !== rows) canvas.height = rows
    const style = getComputedStyle(canvas)
    const hover = style.getPropertyValue('--ImGui_TextureEditor_Cell_Hovered') || '#fff'
    const select = style.getPropertyValue('--ImGui_TextureEditor_Cell_Selected') || '#fb1'
    const listed = look.hovered === undefined ? undefined : scene.byKey.get(look.hovered)
    const version = imagesVersion()
    const outlines = [hovered, listed]
      .filter((node) => node !== undefined && node !== selected)
      .map((node) => ({ node: node!, color: hover, width: 1.5 }))
    draw(
      context,
      {
        scene,
        order,
        moved: shift,
        camera,
        width,
        height,
        bounds: look.showBounds,
        text: look.showText,
        font: style.fontFamily,
        image: (name, color) =>
          version === undefined ? undefined : shared.movieImages.tinted(api, version, name, color),
        outlines: selected ? [...outlines, { node: selected, color: select, width: 2, origin: true }] : outlines,
      },
      dpr,
    )
  })

  const middle = $derived({ x: width / 2, y: height / 2 })
  const toFit = () => void (look.camera = undefined)
  const toActualSize = () => void (look.camera = zoomAt(camera, middle, 1))

  function at(event: MouseEvent): Point {
    const { left, top } = box!.getBoundingClientRect()
    return { x: event.clientX - left, y: event.clientY - top }
  }

  function wheel(event: WheelEvent) {
    event.preventDefault()
    if (event.deltaY && !press) {
      look.camera = zoomAt(camera, at(event), camera.zoom * (event.deltaY < 0 ? 1.15 : 1 / 1.15))
    }
  }

  function down(event: PointerEvent) {
    if (press || !scene || event.button > 1) return
    // The middle button would scroll
    event.preventDefault()
    box!.focus({ preventScroll: true })
    box!.setPointerCapture(event.pointerId)
    const from = at(event)
    const id = event.pointerId
    if (event.button === 1 || isSpace) {
      press = { kind: 'pan', id, from, camera }
      return
    }
    const leaf = pick(order, toStage(from))
    if (!leaf) return look.select(undefined)
    let node = selected
    const isOther = event.ctrlKey || event.metaKey
    if (!node || !isIn(leaf, node) || isOther) {
      node = isOther ? leaf : namedOrSelf(leaf)
      look.select(node, true)
    }
    press = { kind: 'move', id, from, node, isDragging: false }
  }

  function move(event: PointerEvent) {
    const to = at(event)
    pointer = to
    if (press?.id !== event.pointerId) return
    const [x, y] = [to.x - press.from.x, to.y - press.from.y]
    if (press.kind === 'pan') {
      look.camera = { ...press.camera, x: press.camera.x + x, y: press.camera.y + y }
      return
    }
    // A click with a hand that isn't still moves nothing
    if (!press.isDragging && Math.hypot(x, y) < 3) return
    const { node } = press
    if (!scene || scene.byKey.get(node.key) !== node) return cancel()
    if (!press.isDragging) press = { ...press, isDragging: true }
    moved = { scene, node, by: { x: x / camera.zoom, y: y / camera.zoom } }
  }

  function up(event: PointerEvent) {
    if (press?.id !== event.pointerId) return
    const isDrag = press.kind === 'move' && press.isDragging
    press = undefined
    if (isDrag && moved) void moveBy(moved.node, moved.by)
  }

  function cancel() {
    press = moved = undefined
  }

  async function moveBy(node: SceneNode, by: Point) {
    const mine = moved
    try {
      const changes = await movie.edit(node, { kind: 'Move', ...by, whole: look.wholeTrack })
      if (!changes && moved === mine) moved = undefined
    } catch (error) {
      if (moved === mine) moved = undefined
      report(error)
    }
  }

  function key(event: KeyboardEvent) {
    if (event.key === ' ') isSpace = true
    else if (event.key === 'Escape') {
      if (press) cancel()
      else if (selected) look.select(undefined)
      else return
    } else if (press || !selected || event.ctrlKey || event.metaKey || event.altKey) return
    else if (event.key === 'Backspace') {
      if (selected.parent) look.select(selected.parent, true)
    } else {
      const step = event.shiftKey ? 10 : 1
      const by = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[event.key]
      if (!by) return
      void moveBy(selected, { x: by[0]!, y: by[1]! })
    }
    event.preventDefault()
    event.stopPropagation()
  }

  function keyUp(event: KeyboardEvent) {
    // macOS can omit the Space keyup while Command is held.
    if (event.key === ' ' || (event.key === 'Meta' && navigator.platform.startsWith('Mac'))) isSpace = false
  }

  const cog = (): MenuItem[] => {
    const toggle = (key: string, name: 'showBounds' | 'showText' | 'wholeTrack') => ({
      label: t(key),
      tip: t(`${key}_TT`),
      checked: look[name],
      onselect: () => void (look[name] = !look[name]),
    })
    return [
      action('TEXVIEW_Movie_Fit', toFit),
      action('TEXVIEW_Cog_Movie_Actual_Size', toActualSize),
      '-',
      toggle('TEXVIEW_Cog_Movie_Show_Bounds', 'showBounds'),
      toggle('TEXVIEW_Cog_Movie_Show_Text', 'showText'),
      toggle('TEXVIEW_Movie_Move_Whole_Track', 'wholeTrack'),
    ]
  }
</script>

<div class="page">
  <MovieAnswer {movie}>
    {#snippet children(scene)}
      <Toolbar label={t('TEXVIEW_Movie_Window_Stage')}>
        <Menu icon="Cogs" label={t('TEXVIEW_List_Options', t('TEXVIEW_Movie_Window_Stage'))} items={cog} />
        <IconButton icon="Expand" label={t('TEXVIEW_Movie_Fit')} tip={t('TEXVIEW_Movie_Fit_TT')} onclick={toFit} />
        <IconButton
          icon="Undo"
          label={t('TEXVIEW_Cog_Movie_Actual_Size')}
          tip={t('TEXVIEW_Cog_Movie_Actual_Size_TT')}
          onclick={toActualSize}
        />
        {#if scene.frameCount > 1}
          <Frames
            frame={look.frames.root}
            count={scene.frameCount}
            labels={scene.labels}
            tip={t('TEXVIEW_Movie_Root_Frame_TT')}
            onshow={(root) => (look.frames = { ...look.frames, root })}
          />
        {/if}
        <span class="zoom">{Math.round(camera.zoom * 100)}%</span>
        <span class="help" {@attach tooltip({ text: t('TEXVIEW_Movie_Canvas_Help_TT'), wide: true })}>(?)</span>
      </Toolbar>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex: it has keys -->
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions: and the pointer -->
      <div
        class="stage"
        bind:this={box}
        bind:clientWidth={width}
        bind:clientHeight={height}
        role="application"
        aria-label={t('TEXVIEW_Movie_Window_Stage') + (selected ? `: ${namePath(selected)}` : '')}
        tabindex="0"
        onwheel={wheel}
        onpointerdown={down}
        onpointermove={move}
        onpointerup={up}
        onpointercancel={cancel}
        onpointerleave={() => (pointer = undefined)}
        onkeydown={key}
        onkeyup={keyUp}
        onblur={() => (isSpace = false)}
      >
        <canvas bind:this={canvas}></canvas>
        {#if about && pointer}
          <span
            class="about kit-popup"
            style:left="{Math.min(pointer.x + 14, width - 40)}px"
            style:top="{pointer.y + 18}px"
          >
            {about}
          </span>
        {/if}
      </div>
    {/snippet}
  </MovieAnswer>
  <Transfers {shared} />
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .zoom {
    min-width: 3rem;
    align-self: center;
  }

  .help {
    align-self: center;
    color: var(--kit-muted);
  }

  .stage {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    touch-action: none;
  }

  canvas {
    position: absolute;
    width: 100%;
    height: 100%;
  }

  .about {
    position: absolute;
    padding: 0.2rem 0.4rem;
    white-space: pre;
    pointer-events: none;
  }
</style>
