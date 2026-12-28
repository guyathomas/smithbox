<script lang="ts">
  import { Checkbox, Section } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import { disabled, effectFilters, filters, overlays, pref, type Filter } from './controls'
  import { l } from './shared.svelte'
  const prefs = settingsOf(filters.map(pref))
  const values = $derived(prefs.values)
</script>

{#snippet toggle(key: Filter)}
  <Checkbox
    checked={values[pref(key)] ?? true}
    disabled={disabled(key, values)}
    tip={l(key + '_TT')}
    onchange={(value) => prefs.set({ [pref(key)]: value })}
  >
    {l(key)}
  </Checkbox>
{/snippet}
<div class="filters">
  <p>{l('SimulationFilters_Hint')}</p>
  <Section title={l('SimulationFilters_Effects_Header')} tip={l('SimulationFilters_Effects_Header_TT')}>
    {#each effectFilters as key (key)}{@render toggle(key)}{/each}
  </Section>
  <Section title={l('SimulationFilters_Overlays_Header')} tip={l('SimulationFilters_Overlays_Header_TT')}>
    {#each overlays as key (key)}{@render toggle(key)}{/each}
  </Section>
  <Section title={l('SimulationFilters_Camera_Header')}>{@render toggle('Frame_On_Select')}</Section>
  <Section title={l('SimulationFilters_Properties_Header')}>{@render toggle('Show_Community_Names')}</Section>
</div>

<style>
  .filters {
    display: grid;
    gap: 0.5rem;
    padding: 0.45rem;
  }
  p {
    margin: 0;
    color: var(--kit-muted);
  }
</style>
