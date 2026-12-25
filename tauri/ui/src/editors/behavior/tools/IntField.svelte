<!-- A whole number within limits. What is none is as if nothing was typed. -->
<script lang="ts">
  import { NumberField, tooltip } from '$lib/kit'

  interface Props {
    value: number
    min?: number
    max?: number
    label: string
    tip: string
    onchange: (value: number) => void
  }

  let { value, min = -(2 ** 31), max = 2 ** 31 - 1, label, tip, onchange }: Props = $props()

  function commit(text: string) {
    if (/^\s*[+-]?\d+\s*$/.test(text)) onchange(Math.max(min, Math.min(max, Number(text))))
  }
</script>

<NumberField value={String(value)} oncommit={commit} {label} {@attach tooltip({ text: tip, wide: true })} />
