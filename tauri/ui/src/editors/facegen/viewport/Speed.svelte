<script lang="ts">
  import { RangeField, tooltip } from '$lib/kit'
  import { l, speedLabel, type Preview } from './preview.svelte'
  let { preview }: { preview: Preview } = $props()
  const speed = $derived(preview.camera?.speed ?? 20)
</script>

<div class="speed" {@attach tooltip(l('Viewport_Turntable_Speed_TT'))}>
  <span>{speedLabel(speed)}</span>
  <RangeField
    label={l('Viewport_Turntable_Speed_TT')}
    value={speed}
    bare
    range={{ min: 5, max: 90, step: 1, perUnit: 1 }}
    onchange={(speed) => preview.send({ kind: 'Speed', speed })}
  />
</div>

<style>
  .speed {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-width: 13rem;
    padding: 0.25rem;
  }
  span {
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
</style>
