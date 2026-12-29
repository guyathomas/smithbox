<script lang="ts">
  import { Checkbox } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import { run } from '../../map/ui/shared.svelte'
  import { axes, l } from './shared'
  import NumberSetting from './NumberSetting.svelte'
  import Toggle from './Toggle.svelte'

  let { config }: { config: LiveSettings } = $props()
  const fields = ['Position', 'Rotation', 'Scale'] as const
</script>

{#each fields as field (field)}
  <div class="ranges">
    <strong>{l(field)}</strong><span>{l('Minimum')}</span><span>{l('Maximum')}</span>
    {#each axes as axis (axis)}
      {const key = $derived(`Scrambler_Randomise${field}_${axis}` as const)}
      {const name = $derived(l(field) + ' ' + axis)}
      <Checkbox checked={!!config.value?.[key]} onchange={(v) => run(config.change({ [key]: v }))}>
        <span title={name}>{axis}</span>
      </Checkbox>
      <NumberSetting {config} field={`Scrambler_OffsetMin_${field}_${axis}`} label={l('From', name)} />
      <NumberSetting {config} field={`Scrambler_OffsetMax_${field}_${axis}`} label={l('To', name)} />
    {/each}
  </div>
{/each}
<Toggle {config} field="Scrambler_RandomiseScale_SharedScale" label={l('SharedScale')} />

<style>
  .ranges {
    display: grid;
    grid-template-columns: minmax(4.5rem, auto) repeat(2, minmax(0, 1fr));
    align-items: center;
    gap: 0.35rem;
    margin: 0.3rem 0;
  }
</style>
