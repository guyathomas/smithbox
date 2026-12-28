<script lang="ts">
  import { Checkbox, NumberField } from '$lib/kit'
  import type { PointOptions } from '../../../bindings/ed-maptools/creation'
  import { run } from '../../map/ui/shared.svelte'
  import { checked, pt, l } from './shared'

  type Angles = PointOptions['angles']
  let { angles, configure }: { angles: Angles; configure: (options: Partial<PointOptions>) => Promise<unknown> } =
    $props()
  let saved = $state<Angles>([null, [0, 360], null])
  const enabled = $derived(angles.some((x) => x !== null))
  function toggle(on: boolean) {
    if (!on && enabled) saved = [...angles]
    run(configure({ angles: on ? $state.snapshot(saved) : [null, null, null] }))
  }
  function update(index: number, value: [number, number] | null) {
    const changed: Angles = [...angles]
    changed[index] = value
    if (changed.some((x) => x !== null)) saved = changed
    return configure({ angles: changed })
  }
</script>

<Checkbox checked={enabled} onchange={toggle}>{pt('Random_Rotation_Enable')}</Checkbox>
{#if enabled}
  {#each ['X', 'Y', 'Z'] as axis, i (axis)}
    {const range = $derived(angles[i])}
    <div>
      <Checkbox checked={!!range} onchange={(v) => run(update(i, v ? [0, 360] : null))}>
        {pt('Random_Rotation_Axis_' + axis)}
      </Checkbox>
      {#if range}
        <NumberField
          label={l('From', axis)}
          value={String(range[0])}
          oncommit={(v) => update(i, [checked(v), range[1]])}
        />
        <NumberField
          label={l('To', axis)}
          value={String(range[1])}
          oncommit={(v) => update(i, [range[0], checked(v)])}
        />
      {/if}
    </div>
  {/each}
{/if}

<style>
  div {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) minmax(0, 1fr);
    align-items: center;
    gap: 0.35rem;
  }
</style>
