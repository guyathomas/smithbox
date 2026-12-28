<!-- Map and Model edit the same brush. The viewport reads these settings on each new stroke. -->
<script lang="ts">
  import { callApp, resource } from '$lib/api'
  import { HelpButton, RangeField, Section, Select, t } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  const prefs = settingsOf([
    'MapEditor_CollisionEditor_Brush_Mode',
    'MapEditor_CollisionEditor_Brush_Radius',
    'MapEditor_CollisionEditor_Brush_Interval',
    'MapEditor_CollisionEditor_Smooth_Strength',
    'MapEditor_CollisionEditor_Step',
  ])
  const config = $derived(prefs.values)
  const l = (key: string) => t('MAP_CollisionEditor_' + key)
  const modes = ['Raise', 'Lower', 'Drag', 'Smooth']
  const hotkeys = resource(() => callApp('settings/keybinds'), {
    outdated: (event) => event.kind === 'settings-changed',
  })
  const active = $derived(config.MapEditor_CollisionEditor_Brush_Mode ?? 0)
  const mode = $derived(modes[active] ?? 'Raise')
  const choices = $derived(
    modes.map((name, i) => {
      const bindings = hotkeys.value?.keys
        .find((k) => k.id === 'MapEditor_CollisionEditor_' + name)
        ?.bindings.map((b) => b.text)
        .join(' / ')
      const label = l('Brush_Mode_' + name)
      return { value: String(i), label: bindings ? label + ' (' + bindings + ')' : label }
    }),
  )
  const fields = [
    ['Radius', 'Brush_Radius', 0.01, 0.1, 2],
    ['Step', 'Step', 0.001, 0.01, 0.25],
    ['Smooth_Strength', 'Smooth_Strength', 1, 1, 0.25],
    ['Brush_Interval', 'Brush_Interval', 0.01, 0.01, 0.1],
  ] as const
</script>

<Section title={l('Brush_Header')} tip={l('Brush_Header_TT')}>
  <div class="mode">
    <Select
      label={l('Brush_Header')}
      value={String(active)}
      options={choices}
      tip={l('Brush_Mode_Input_TT')}
      onselect={(value) => prefs.set({ MapEditor_CollisionEditor_Brush_Mode: Number(value) })}
    />
    <HelpButton title={l('Brush_Mode_' + mode)} texts={[l('Brush_Mode_' + mode + '_TT')]} />
  </div>
  <div class="numbers">
    {#each fields as field}
      {const [name, property, min, step, initial] = $derived(field)}
      {const strength = $derived(name === 'Smooth_Strength')}
      {const key = $derived(
        ('MapEditor_CollisionEditor_' + property) as `MapEditor_CollisionEditor_${typeof property}`,
      )}
      {#if name === 'Radius' || (strength && mode === 'Smooth') || (name === 'Step' && (mode === 'Raise' || mode === 'Lower')) || (name === 'Brush_Interval' && mode !== 'Drag')}
        {const label = $derived(l(name + '_Header') + (strength ? ' (%)' : ''))}
        <label title={l(name + '_Header_TT')}>
          <span>{label}</span>
          <RangeField
            {label}
            bare
            range={{ min, max: strength ? 100 : undefined, step }}
            value={(config[key] ?? initial) * (strength ? 100 : 1)}
            onchange={(value) => prefs.set({ [key]: strength ? value / 100 : value })}
          />
        </label>
      {/if}
    {/each}
  </div>
</Section>

<style>
  .mode {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }
  .mode > :global(:first-child) {
    flex: 1;
    min-width: 0;
  }
  .numbers {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(9rem, 100%), 1fr));
    gap: 0.4rem;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    min-width: 0;
  }
</style>
