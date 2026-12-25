<!-- A number as text. Rust reads it, by the type of the field. With `onstep` it has a grip to drag, and Ctrl with the up and
     down arrows steps; the steps are counted here and added in Rust. -->
<script lang="ts" generics="T = undefined">
  import type { ComponentProps } from 'svelte'
  import { drag } from './drag'
  import Icon from './Icon.svelte'
  import { latest } from './latest'
  import TextField from './TextField.svelte'

  type Props = Omit<ComponentProps<typeof TextField<T>>, 'inputmode'> & {
    /**
     * `steps` is counted from where the drag began. First any number of `live`, then `done` or `cancel`. One pixel is one
     * step, with Shift ten and with Alt a tenth.
     */
    onstep?: (steps: number, target: T, phase: 'live' | 'done' | 'cancel') => unknown
  }

  let { onstep, target, class: extra = '', disabled, readonly, ...rest }: Props = $props()

  let field: ReturnType<typeof TextField<T>>
  let steps = 0
  let x = 0
  let held: T

  const live = latest((steps: number, target: T) => onstep?.(steps, target, 'live'))
  const grip = drag({
    threshold: 2,
    cursor: 'ew-resize',
    start: (event) => {
      steps = 0
      x = event.clientX
      held = $state.snapshot(target) as T
    },
    move: ({ x: now, event }) => {
      steps += (now - x) * (event.shiftKey ? 10 : event.altKey ? 0.1 : 1)
      x = now
      live.call(Math.round(steps), held)
    },
    end: () => {
      live.clear()
      onstep?.(Math.round(steps), held, 'done')
    },
    cancel: () => {
      live.clear()
      onstep?.(0, held, 'cancel')
    },
  })

  export function focus() {
    field.focus()
  }

  function key(event: KeyboardEvent) {
    const up = event.key === 'ArrowUp'
    // Command too, as on a Mac Ctrl with an arrow belongs to the system
    const ctrl = event.ctrlKey || event.metaKey
    if (!onstep || disabled || readonly || !ctrl || !(up || event.key === 'ArrowDown')) return
    event.preventDefault()
    event.stopPropagation()
    const input = event.target as HTMLInputElement
    // What was typed comes first
    input.blur()
    input.focus()
    onstep((up ? 1 : -1) * (event.shiftKey ? 10 : 1), $state.snapshot(target) as T, 'done')
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<span class={['number', { grip: onstep && !disabled && !readonly }]} onkeydown={key}>
  <TextField
    {...rest as ComponentProps<typeof TextField<T>>}
    bind:this={field}
    {target}
    {disabled}
    {readonly}
    inputmode="decimal"
    class={['kit-number', extra]}
  />
  {#if onstep && !disabled && !readonly}<span class="handle" {@attach grip}><Icon name="ArrowsH" /></span>{/if}
</span>

<style>
  .number {
    display: flex;
    position: relative;
    flex: 1;
    min-width: 0;
    font-variant-numeric: tabular-nums;
  }

  .grip :global(.kit-number) {
    padding-right: 1.5rem;
  }

  .handle {
    display: flex;
    position: absolute;
    top: 1px;
    right: 1px;
    align-items: center;
    height: calc(var(--kit-control) - 2px);
    padding: 0 0.2rem;
    color: var(--kit-muted);
    cursor: ew-resize;
    opacity: 0.45;
    touch-action: none;
  }

  .number:hover .handle {
    opacity: 1;
  }
</style>
