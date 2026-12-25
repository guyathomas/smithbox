<!-- A number that is dragged or typed. While it is dragged the clip already follows, and its end is one step. -->
<script lang="ts">
  import { TextField } from '$lib/kit'
  import { parse, type Range } from '$lib/kit/range'

  interface Props {
    value: number
    /** The slider goes from one end to the other. What is typed may go further with `free`. */
    range: Range & { min: number; max: number }
    label: string
    /** After the number. */
    unit?: string
    disabled?: boolean
    live: (value: number) => void
    done: (value: number) => unknown
    cancel: () => void
  }
  const { value, range, label, unit = '', disabled = false, live, done, cancel }: Props = $props()

  let moved = $state<number>()
  let isHeld = false

  function drag(value: number) {
    isHeld = true
    moved = value
    live(value)
  }
  async function finish(value: number) {
    // Escape came first
    if (!isHeld) return
    isHeld = false
    try {
      await done(value)
    } finally {
      if (!isHeld) moved = undefined
    }
  }
  function key(event: KeyboardEvent & { currentTarget: HTMLInputElement }) {
    if (event.key !== 'Escape' || !isHeld) return
    event.stopPropagation()
    isHeld = false
    moved = undefined
    event.currentTarget.value = String(value)
    cancel()
  }
</script>

<div class="slider">
  <input
    type="range"
    min={range.min}
    max={range.max}
    step={range.step}
    value={moved ?? value}
    aria-label={label}
    {disabled}
    oninput={(event) => drag(event.currentTarget.valueAsNumber)}
    onchange={(event) => void finish(event.currentTarget.valueAsNumber)}
    onkeydown={key}
  />
  <TextField
    value={`${moved ?? value}${unit}`}
    {label}
    {disabled}
    oncommit={async (text) => done(parse(text.replace(unit, ''), range))}
  />
</div>

<style>
  .slider {
    display: grid;
    grid-template-columns: minmax(3rem, 1fr) 4rem;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
  }

  input {
    width: 100%;
    min-width: 0;
    margin: 0;
    accent-color: var(--kit-accent);
  }
</style>
