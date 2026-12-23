<!-- A number with a grip. While it is dragged only the field follows; the setting changes at the end. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { NumberField } from '$lib/kit'
  import type { Range } from './definitions/define'
  import { fit, parse, span } from './number'

  interface Props {
    value: number
    range: Range
    label: string
    disabled?: boolean
    onchange: (value: number) => Promise<unknown>
    /** After it, on the same line. */
    children?: Snippet
  }

  let { value, range, label, disabled = false, onchange, children }: Props = $props()

  /** What is shown, until the setting changes again. */
  let shown = $derived(value)

  async function change(next: number) {
    shown = next
    try {
      if (next !== value) await onchange(next)
    } catch (error) {
      shown = value
      throw error
    }
  }

  function step(steps: number, _: undefined, phase: 'live' | 'done' | 'cancel') {
    const next = fit(value + steps * (range.step ?? 1), range)
    if (phase === 'done') return change(next)
    shown = phase === 'cancel' ? value : next
  }
</script>

<div class="row">
  <NumberField
    value={String(shown)}
    {label}
    {disabled}
    oncommit={async (text) => change(parse(text, range))}
    onstep={step}
  />
  {#if span(range)}<span class="span">{span(range)}</span>{/if}
  {@render children?.()}
</div>

<style>
  .row {
    display: flex;
    align-items: baseline;
    gap: 0.6rem;
  }

  .row :global(.number) {
    width: 9rem;
  }

  .span {
    color: var(--kit-muted);
    white-space: nowrap;
  }
</style>
