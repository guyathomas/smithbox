<!-- A swatch that opens a picker. What is picked shows at once through `onlive`, and applies when the picker is left. Escape
     takes it back. -->
<script lang="ts" generics="T = undefined">
  import { onDestroy } from 'svelte'
  import { t } from './backend.svelte'
  import { fromHex, fromHsv, toCss, toHex, toHsv, type Color, type Hsv } from './color'
  import { drag } from './drag'
  import { finishEdits } from './edit.svelte'
  import { latest } from './latest'
  import Popup from './Popup.svelte'
  import TextField from './TextField.svelte'
  import { tooltip } from './tooltip'

  interface Props {
    value: Color
    alpha?: boolean
    target?: T
    label: string
    oncommit?: (color: Color, target: T) => unknown
    /** While it is picked; only the newest when Rust is slower. */
    onlive?: (color: Color, target: T) => unknown
    /** Escape after `onlive`. */
    oncancel?: (target: T) => void
    disabled?: boolean | string
  }

  let { value, alpha = false, target, label, oncommit, onlive, oncancel, disabled = false }: Props = $props()

  let open = $state(false)
  let button = $state<HTMLButtonElement>()
  /** The hue is kept by itself: a grey has none, and it would jump. */
  let hsv = $state<Hsv>({ h: 0, s: 0, v: 0 })
  let a = $state(1)
  /** What was picked. No state: while the component is taken down, state reads as it was before. */
  let last: Color | undefined
  let held: { target: T; start: Color } | undefined

  const picked = $derived(fromHsv(hsv, a))
  const live = latest((color: Color, target: T) => onlive?.(color, target))

  function show() {
    if (disabled) return
    if (open) return finish()
    held = { target: $state.snapshot(target) as T, start: { ...value } }
    hsv = toHsv(value)
    a = value.a
    last = undefined
    open = true
  }

  function pick(next: Partial<Hsv>, nextAlpha = a) {
    const inside = (part: number) => Math.max(0, Math.min(part, 1))
    const now = {
      h: Math.max(0, Math.min(next.h ?? hsv.h, 359.9)),
      s: inside(next.s ?? hsv.s),
      v: inside(next.v ?? hsv.v),
    }
    hsv = now
    a = inside(nextAlpha)
    last = fromHsv(now, inside(nextAlpha))
    if (held) live.call(last, held.target)
  }

  function finish() {
    // What is typed in the picker belongs to the colour
    if (held) finishEdits()
    const done = held
    held = undefined
    open = false
    live.clear()
    if (done && last) void oncommit?.(last, done.target)
    last = undefined
  }

  function closed(reason: string) {
    if (reason !== 'escape') return finish()
    const done = held
    held = undefined
    live.clear()
    if (done && last) oncancel?.(done.target)
    last = undefined
  }

  function hex(text: string) {
    const color = fromHex(text, a)
    if (color) pick(toHsv(color), color.a)
  }

  let square = $state<HTMLDivElement>()
  function pickAt(x: number, y: number) {
    if (!square) return
    const box = square.getBoundingClientRect()
    pick({ s: (x - box.left) / box.width, v: 1 - (y - box.top) / box.height })
  }
  let start: { hsv: Hsv; last: Color | undefined } | undefined
  const dragging = drag({
    threshold: 0,
    cursor: 'crosshair',
    start: (event) => {
      start = { hsv: { ...hsv }, last }
      pickAt(event.clientX, event.clientY)
    },
    move: ({ x, y }) => pickAt(x, y),
    cancel: () => {
      if (!start) return
      pick(start.hsv)
      last = start.last
    },
  })

  function squareKey(event: KeyboardEvent) {
    const by = event.shiftKey ? 0.1 : 0.01
    if (event.key === 'ArrowLeft') pick({ s: hsv.s - by })
    else if (event.key === 'ArrowRight') pick({ s: hsv.s + by })
    else if (event.key === 'ArrowUp') pick({ v: hsv.v + by })
    else if (event.key === 'ArrowDown') pick({ v: hsv.v - by })
    else return
    event.preventDefault()
    event.stopPropagation()
  }

  function boxKey(event: KeyboardEvent) {
    if (event.key !== 'Enter') return
    event.preventDefault()
    event.stopPropagation()
    finish()
  }

  onDestroy(finish)
</script>

<button
  type="button"
  class="swatch"
  bind:this={button}
  aria-label="{label}: {toHex(open ? picked : value, alpha)}"
  aria-haspopup="dialog"
  aria-expanded={open}
  aria-disabled={disabled ? 'true' : undefined}
  style:--color={toCss(open ? picked : value)}
  onclick={show}
  {@attach tooltip(typeof disabled === 'string' ? disabled : undefined)}
></button>

<Popup bind:open anchor={button} onclose={closed}>
  <div class="picker" role="dialog" aria-label={label} tabindex="-1" data-focus-home onkeydown={boxKey}>
    <!-- svelte-ignore a11y_autofocus -->
    <div
      class="square"
      bind:this={square}
      style:--hue={toCss(fromHsv({ h: hsv.h, s: 1, v: 1 }, 1))}
      role="slider"
      tabindex="0"
      autofocus
      aria-label={t('KIT_Color_Saturation_Brightness')}
      aria-valuenow={Math.round(hsv.v * 100)}
      aria-valuetext="{Math.round(hsv.s * 100)} %, {Math.round(hsv.v * 100)} %"
      onkeydown={squareKey}
      {@attach dragging}
    >
      <span class="dot" style:left="{hsv.s * 100}%" style:top="{(1 - Math.min(hsv.v, 1)) * 100}%"></span>
    </div>
    <input
      type="range"
      class="hue"
      min="0"
      max="359"
      value={hsv.h}
      aria-label={t('KIT_Color_Hue')}
      oninput={(event) => pick({ h: event.currentTarget.valueAsNumber })}
    />
    {#if alpha}
      <input
        type="range"
        class="alpha"
        min="0"
        max="1"
        step="0.01"
        value={a}
        style:--color={toCss({ ...picked, a: 1 })}
        aria-label={t('KIT_Color_Alpha')}
        oninput={(event) => pick({}, event.currentTarget.valueAsNumber)}
      />
    {/if}
    <TextField value={toHex(picked, alpha)} oncommit={hex} label={t('KIT_Color_Hex')} />
  </div>
</Popup>

<style>
  .swatch,
  .alpha {
    --squares: conic-gradient(#888 25%, #ccc 0 50%, #888 0 75%, #ccc 0) 0 0 / 0.6rem 0.6rem;
  }

  .swatch {
    flex: none;
    width: 2.4rem;
    height: var(--kit-control);
    padding: 0;
    border: 1px solid var(--kit-line);
    border-radius: 0;
    background: linear-gradient(var(--color) 0 0), var(--squares);
  }

  .swatch[aria-disabled] {
    opacity: 0.5;
  }

  .picker {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    width: 15rem;
    padding: 0.5rem;
    outline: none;
  }

  .square {
    position: relative;
    height: 10rem;
    background: linear-gradient(transparent, #000), linear-gradient(to right, #fff, transparent), var(--hue);
    cursor: crosshair;
    touch-action: none;
  }

  .dot {
    position: absolute;
    width: 0.8rem;
    height: 0.8rem;
    margin: -0.4rem;
    border: 2px solid #fff;
    border-radius: 50%;
    box-shadow: 0 0 0 1px #000;
    pointer-events: none;
  }

  input[type='range'] {
    appearance: none;
    height: 0.9rem;
    margin: 0;
  }

  .hue {
    background: linear-gradient(to right, #f00, #ff0, #0f0, #0ff, #00f, #f0f, #f00);
  }

  .alpha {
    background: linear-gradient(to right, transparent, var(--color)), var(--squares);
  }

  input::-webkit-slider-thumb {
    appearance: none;
    width: 0.45rem;
    height: 1.2rem;
    border: 1px solid #000;
    background: #fff;
  }
</style>
