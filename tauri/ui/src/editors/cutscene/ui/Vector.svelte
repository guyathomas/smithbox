<!-- A position or the like in a form. Nothing but the form changes with it. -->
<script lang="ts">
  import { RangeField } from '$lib/kit'

  interface Props {
    value: readonly [number, number, number]
    label: string
    onchange: (value: [number, number, number]) => void
  }
  let { value, label, onchange }: Props = $props()

  const set = (at: number, part: number) => {
    const [x, y, z] = value
    onchange([at === 0 ? part : x, at === 1 ? part : y, at === 2 ? part : z])
  }
</script>

<div class="vector" role="group" aria-label={label}>
  {#each ['X', 'Y', 'Z'] as axis, at (axis)}
    <RangeField
      value={Number(value[at]!.toFixed(3))}
      range={{ step: 0.1, perUnit: 1000 }}
      label="{label} {axis}"
      onchange={(part) => set(at, part)}
      bare
    />
  {/each}
</div>

<style>
  .vector {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.2rem;
  }
</style>
