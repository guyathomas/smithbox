<!-- A number with a grip, for a setting of the program. The page knows what it may be. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import NumberField from './NumberField.svelte'
  import { fit, move, parse, span, type Range } from './range'

  interface Props {
    value: number
    range: Range
    label: string
    disabled?: boolean
    onchange: (value: number) => unknown
    /** It also changes while it is dragged. Else only the field follows until the end. */
    live?: boolean
    /** Without the text about what it can be. */
    bare?: boolean
    /** After it, on the same line. */
    children?: Snippet
  }

  let { value, range, label, disabled = false, onchange, live = false, bare = false, children }: Props = $props()

  /** What is shown, until the setting changes again. */
  let shown = $derived(value)
  /** While it is dragged, whatever comes back of it. */
  let dragged = $state<number>()

  async function change(next: number) {
    const before = value
    shown = next
    try {
      if (next !== before) await onchange(next)
    } catch (error) {
      shown = value
      throw error
    }
  }

  function step(steps: number, start: number, phase: 'live' | 'done' | 'cancel') {
    const next = phase === 'cancel' ? start : move(start, steps, range)
    if (phase === 'live') {
      dragged = next
      return live ? change(next) : undefined
    }
    dragged = undefined
    if (phase === 'done' || live) return change(next)
    shown = value
  }
</script>

<div class="range">
  <NumberField
    value={String(dragged ?? shown)}
    target={fit(value, {})}
    {label}
    {disabled}
    oncommit={async (text) => change(parse(text, range))}
    onstep={step}
  />
  {#if !bare && span(range)}<span class="span">{span(range)}</span>{/if}
  {@render children?.()}
</div>

<style>
  .range {
    display: flex;
    align-items: baseline;
    gap: 0.6rem;
  }

  .range :global(.number) {
    width: 9rem;
  }

  .span {
    color: var(--kit-muted);
    white-space: nowrap;
  }
</style>
