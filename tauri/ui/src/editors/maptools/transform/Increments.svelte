<script lang="ts">
  import { Button, Select, Section } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import { run } from '../../map/ui/shared.svelte'
  import { l, next, position, rotation, steps, positionIndex, rotationIndex } from './shared'
  import NumberSetting from './NumberSetting.svelte'

  let { config, turn = false }: { config: LiveSettings; turn?: boolean } = $props()
  const index = $derived(turn ? rotationIndex : positionIndex)
  const prefix = $derived(turn ? rotation : position)
  const active = $derived(config.value?.[index] ?? 0)
  const choices = $derived(
    steps.map((i) => ({
      value: String(i),
      label: `${i + 1} · ${config.value?.[`${prefix}_${i}`]}${turn ? '°' : ''}`,
    })),
  )
  const choose = (n: number) => run(config.change({ [index]: n }))
  let open = $state(false)
</script>

<div class="steps">
  <Button aria-label={l('Previous')} onclick={() => choose(next(active, true))}>−</Button>
  <Select label={l('Step')} value={String(active)} options={choices} onselect={(v) => choose(Number(v))} />
  <Button aria-label={l('Next')} onclick={() => choose(next(active))}>+</Button>
</div>
<Section title={l('Configure')} bind:open>
  {#each steps as i (i)}
    <div class="entry">
      <span>{l('StepN', i + 1)}</span>
      <NumberSetting {config} field={`${prefix}_${i}`} label={l('StepN', i + 1)} />
    </div>
  {/each}
</Section>

<style>
  .steps,
  .entry {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: center;
    gap: 0.35rem;
  }
  .entry {
    grid-template-columns: minmax(5rem, 1fr) minmax(0, 1fr);
    margin-bottom: 0.25rem;
  }
</style>
