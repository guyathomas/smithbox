<script lang="ts">
  import { Checkbox, RangeField, Section, tooltip } from '$lib/kit'
  import { l } from './session.svelte'
  import { blend, filters, fx, overlays, target, tip, type Toggle } from './filters'
  const { settings } = filters()
</script>

{#snippet toggle([key, text]: Toggle, disabled = false)}
  <Checkbox
    {disabled}
    tip={tip(text)}
    checked={settings.values[key] ?? false}
    onchange={(value) => settings.set({ [key]: value })}
  >
    {l(text)}
  </Checkbox>
{/snippet}
<div class="filters">
  <p>{l('Filters_Hint')}</p>
  <Section title={l('Filters_Effects_Header')} tip={tip('Filters_Effects_Header')}>
    {#each fx as flag, i (flag[0])}{@render toggle(flag, i > 0 && !settings.values.LuaEditor_TimeAct_Effects)}{/each}
  </Section>
  <Section title={l('Filters_Overlays_Header')} tip={tip('Filters_Overlays_Header')}>
    {#each overlays as flag (flag[0])}{@render toggle(flag)}{/each}
  </Section>
  <Section title={l('Filters_Characters_Header')}>{@render toggle(target)}</Section>
  <Section title={l('Filters_Animation_Header')}>
    {@render toggle(blend)}
    <span {@attach tooltip(tip('Filters_Blend_Default'))}>{l('Filters_Blend_Default')}</span>
    <RangeField
      label={l('Filters_Blend_Default')}
      disabled={!settings.values.LuaEditor_Blend_Animations}
      value={settings.values.LuaEditor_Blend_Default_Time ?? 0.2}
      range={{ min: 0, max: 2, step: 0.01 }}
      onchange={(value) => settings.set({ LuaEditor_Blend_Default_Time: value })}
    />
  </Section>
</div>

<style>
  .filters {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    overflow: auto;
    padding: 0.4rem;
    height: 100%;
  }
  p {
    margin: 0;
    color: var(--ImGui_TextDisabled);
  }
</style>
