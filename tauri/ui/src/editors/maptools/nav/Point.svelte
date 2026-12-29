<script lang="ts">
  import { NumberField, parse } from '$lib/kit'
  type Point = [number, number, number]
  const { label, value, onchange }: { label: string; value: Point; onchange: (value: Point) => unknown } = $props()
  function apply(i: number, text: string) {
    const next: Point = [...value]
    next[i] = parse(text, {})
    return onchange(next)
  }
</script>

<div class="points">
  {#each ['X', 'Y', 'Z'] as axis, i}
    <NumberField
      label={label + ' ' + axis}
      value={String(value[i])}
      target={i}
      oncommit={(text, index) => apply(index, text)}
    />
  {/each}
</div>
