<!-- One byte. Where the game gives it a value, that is what is shown and typed, with the byte beside it. -->
<script lang="ts">
  import { ApiError } from '$lib/api'
  import { t, TextField, tooltip } from '$lib/kit'
  import type { PartProps } from '$lib/props'
  import type { Place } from '$lib/props'
  import { readValue, valueOf, valueText, type Span } from './slider'

  let { data, row, cell, place, edit, live, cancel }: PartProps = $props()

  const trim = (value: number) => String(Number(value.toFixed(2)))

  const { range, neutral } = $derived(data as { range: Span | null; neutral: number })
  /** While it is dragged, or on its way. */
  let moved = $state<number>()
  let problem = $state<string>()
  const byte = $derived(moved ?? Number(cell.text[0] ?? 0))
  const shown = $derived(range ? valueText(range, valueOf(range, byte)) : String(byte))
  const tip = $derived(
    range
      ? t('FACEGEN_Slider_Game_Value', valueOf(range, byte).toFixed(2), byte, trim(range[0]), trim(range[1]))
      : t('FACEGEN_Field_Byte_Value', byte),
  )

  /** The face that a drag began on, whatever is shown by its end. */
  let start: Place | undefined

  async function send(value: number, of: Place) {
    moved = value
    try {
      await edit([String(value)], of)
      problem = undefined
    } catch (error) {
      problem = ApiError.from(error).message
    } finally {
      if (moved === value) moved = undefined
    }
  }

  function drag(value: number) {
    start ??= place
    moved = value
    // The end of the drag says what fails
    live([String(value)], start).catch(() => undefined)
  }

  function done(value: number) {
    const of = start ?? place
    start = undefined
    void send(value, of)
  }

  function stop(event: KeyboardEvent) {
    if (event.key !== 'Escape' || !start) return
    event.stopPropagation()
    const of = start
    start = undefined
    moved = undefined
    void cancel(of).catch(() => undefined)
  }

  async function type(text: string, of: Place) {
    const value = readValue(text, range)
    if (value === undefined) throw new Error(t('FACEGEN_Slider_Not_A_Number', text))
    await edit([String(value)], of)
    problem = undefined
  }
</script>

<div class="slider">
  <span class="track" style:--neutral={neutral / 255} {@attach tooltip(tip)}>
    <input
      type="range"
      min="0"
      max="255"
      step="1"
      value={byte}
      aria-label={row.label}
      aria-valuetext={shown}
      oninput={(event) => drag(event.currentTarget.valueAsNumber)}
      onchange={(event) => done(event.currentTarget.valueAsNumber)}
      onkeydown={stop}
    />
  </span>
  <TextField
    value={shown}
    target={place}
    label={t('FACEGEN_Slider_Value', row.label)}
    error={problem}
    oncommit={type}
  />
  {#if range}<span class="byte" {@attach tooltip(tip)}>{byte}</span>{/if}
</div>

<style>
  .slider {
    display: grid;
    grid-template-columns: minmax(3rem, 1fr) 4.5rem 2rem;
    flex: 1;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
  }

  .track {
    position: relative;
    display: flex;
    min-width: 0;
  }

  /* The middle, below the thumb's way */
  .track::after {
    position: absolute;
    bottom: -1px;
    left: calc(8px + (100% - 16px) * var(--neutral));
    width: 1px;
    height: 4px;
    background: var(--kit-muted);
    content: '';
    pointer-events: none;
  }

  input {
    width: 100%;
    min-width: 0;
    margin: 0;
    accent-color: var(--kit-accent);
  }

  .byte {
    color: var(--kit-muted);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
</style>
