<script lang="ts">
  import { Checkbox, ColorField, Section, t, type Color } from '$lib/kit'
  import { settingsOf } from '$lib/shell'

  const types = ['Save_Limit', 'Multiplay_Limit'] as const
  const colors = [...types, 'Selected', 'Hovered'] as const
  const prefs = settingsOf([
    'MapEditor_Display_Forbidden_Regions',
    'MapEditor_Forbidden_Region_Show_Save_Limit',
    'MapEditor_Forbidden_Region_Show_Multiplay_Limit',
    ...colors.map((name) => `MapEditor_Forbidden_Region_${name}_Color` as const),
  ])
  const config = $derived(prefs.values)
  const label = (name: string) => t('MAP_Forbidden_Region_' + name)
  function apply(color: Color, key: `MapEditor_Forbidden_Region_${(typeof colors)[number]}_Color`) {
    prefs.set({ [key]: { X: Math.round(color.r * 255), Y: Math.round(color.g * 255), Z: Math.round(color.b * 255) } })
  }
</script>

<Section title={t('MAP_MfrEditor_Display_Header')}>
  <Checkbox
    checked={!!config.MapEditor_Display_Forbidden_Regions}
    onchange={(v) => prefs.set({ MapEditor_Display_Forbidden_Regions: v })}
  >
    {t('MAP_MfrEditor_Show_Boxes')}
  </Checkbox>
  {#each colors as name (name)}
    {const key = $derived(`MapEditor_Forbidden_Region_${name}_Color` as const)}
    {const value = $derived(config[key])}
    <div>
      {#if value}
        <ColorField
          label={label(name)}
          value={{ r: value.X / 255, g: value.Y / 255, b: value.Z / 255, a: 1 }}
          target={key}
          oncommit={apply}
        />
      {/if}
      {#if name === 'Save_Limit' || name === 'Multiplay_Limit'}
        {const show = $derived(`MapEditor_Forbidden_Region_Show_${name}` as const)}
        <Checkbox checked={!!config[show]} onchange={(v) => prefs.set({ [show]: v })}>{label(name)}</Checkbox>
      {:else}{label(name)}{/if}
    </div>
  {/each}
</Section>

<style>
  div {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    margin: 0.23rem 0;
  }
</style>
