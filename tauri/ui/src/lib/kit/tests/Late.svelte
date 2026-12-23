<!-- Inputs whose object changes, or which are removed, before Rust has answered. -->
<script lang="ts">
  import { Checkbox, ColorField, Combo, TextField, type Color } from '..'
  import type { Choice } from '$lib/api'

  interface Props {
    kind: 'combo' | 'check' | 'color' | 'two'
    options?: () => Promise<Choice[]>
    onselect?: (value: string, target: number) => unknown
    oncolor?: (color: Color, target: number) => void
    ontext?: (text: string, target: number) => void
  }

  let { kind, options = () => Promise.resolve([]), onselect, oncolor, ontext }: Props = $props()

  let target = $state(1)
  let shown = $state(true)
  let disabled = $state(false)

  export const select = (id: number) => (target = id)
  export const remove = () => (shown = false)
  export const disable = () => (disabled = true)
</script>

{#if !shown}
  gone
{:else if kind === 'combo'}
  <Combo value="0" {options} {target} {onselect} label="Choice" />
{:else if kind === 'check'}
  <Checkbox checked={false} {target} onchange={(on, target) => onselect?.(String(on), target)} label="Box" />
{:else if kind === 'color'}
  <ColorField value={{ r: 0, g: 0, b: 0, a: 1 }} {target} oncommit={oncolor} label="Color" />
{:else}
  <TextField value="" target={1} {disabled} oncommit={ontext} label="First" />
  <TextField value="" target={2} oncommit={ontext} label="Second" />
{/if}
