<script lang="ts" generics="T = undefined">
  import type { Snippet } from 'svelte'
  import { tooltip } from './tooltip'

  interface Props {
    checked: boolean
    /** Some of the objects have it and some don't. */
    mixed?: boolean
    target?: T
    /** The box never changes `checked` itself. A promise that fails puts the tick back. */
    onchange?: (checked: boolean, target: T) => unknown
    /** The name for screen readers, when there is no text beside it. */
    label?: string
    disabled?: boolean | string
    tip?: string
    children?: Snippet
  }

  let { checked, mixed = false, target, onchange, label, disabled = false, tip, children }: Props = $props()

  let sent = $state.raw<{ checked: boolean; base: boolean; about: string }>()
  const about = $derived(JSON.stringify(target))
  const waiting = $derived(sent && sent.base === checked && sent.about === about ? sent : undefined)
  const shown = $derived(waiting?.checked ?? checked)
  const text = $derived([tip, typeof disabled === 'string' ? disabled : ''].filter(Boolean).join('\n\n'))

  async function change(event: Event & { currentTarget: HTMLInputElement }) {
    const box = event.currentTarget
    const mine = (sent = { checked: box.checked, base: checked, about })
    try {
      const result = onchange?.(box.checked, $state.snapshot(target) as T)
      if (result instanceof Promise) {
        await result
        await new Promise((resolve) => setTimeout(resolve, 300))
      }
    } finally {
      if (sent === mine) {
        sent = undefined
        box.checked = checked
        box.indeterminate = mixed
      }
    }
  }
</script>

<label class={['check', { off: disabled }]} {@attach tooltip(text || undefined)}>
  <input
    type="checkbox"
    class="kit-check"
    checked={shown}
    indeterminate={mixed && !waiting}
    aria-label={label}
    aria-disabled={disabled ? 'true' : undefined}
    onclick={(event) => disabled && event.preventDefault()}
    onchange={change}
  />
  {#if children}<span>{@render children()}</span>{/if}
</label>

<style>
  .check {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    min-height: var(--kit-row);
    min-width: 0;
  }

  .off {
    color: var(--kit-muted);
  }

  .off input {
    opacity: 0.5;
  }
</style>
