<script lang="ts">
  import { Button, Checkbox, RangeField, Section, t } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import { l } from './state.svelte'

  const display = ['Hide_Helpers', 'Crosshair', 'Show_Surface', 'Keep_Camera'] as const
  const collision = ['Fall_Protection', 'Assets', 'Dummy_Assets'] as const
  const player = [
    ['Eye_Height', 0.5, 3, 0.05, 1.5],
    ['Height', 0.5, 3.5, 0.05, 1.7],
    ['Radius', 0.1, 1, 0.01, 0.35],
    ['Max_Slope', 10, 80, 1, 50],
  ] as const
  const movement = [
    ['Walk_Speed', 0.5, 15, 0.1, 4],
    ['Run_Speed', 0.5, 30, 0.1, 7],
    ['Jump_Height', 0, 5, 0.05, 1],
    ['Gravity', 1, 60, 0.5, 20],
    ['Step_Height', 0, 1, 0.01, 0.45],
  ] as const
  type Flag = (typeof display)[number] | (typeof collision)[number] | 'Slide_Not_Standable'
  type Parameter = (typeof player)[number] | (typeof movement)[number]
  const key = <K extends Flag | Parameter[0]>(name: K) =>
    ('MapEditor_FirstPerson_' + name) as `MapEditor_FirstPerson_${K}`
  const prefs = settingsOf([
    ...[...display, ...collision].map((name) => key(name)),
    key('Slide_Not_Standable'),
    ...[...player, ...movement].map(([name]) => key(name)),
    'MapEditor_FirstPerson_Layer',
  ])
  const values = $derived(prefs.values)
  function edit(name: Parameter[0], value: number) {
    const changes: Partial<typeof values> = { [key(name)]: value }
    const eye = name === 'Eye_Height' ? value : (values.MapEditor_FirstPerson_Eye_Height ?? 1.5)
    const height = name === 'Height' ? value : (values.MapEditor_FirstPerson_Height ?? 1.7)
    if (height < eye + 0.1) changes.MapEditor_FirstPerson_Height = eye + 0.1
    prefs.set(changes)
  }
  function reset() {
    prefs.set({
      ...Object.fromEntries([...player, ...movement].map(([name, , , , v]) => [key(name), v])),
      MapEditor_FirstPerson_Slide_Not_Standable: true,
    })
  }
</script>

{#snippet flag(name: Flag)}
  <Checkbox checked={!!values[key(name)]} tip={l(name + '_TT')} onchange={(v) => prefs.set({ [key(name)]: v })}>
    {l(name)}
  </Checkbox>
{/snippet}

{#snippet field(entry: Parameter)}
  {const [name, min, max, step, initial] = $derived(entry)}
  {const label = $derived(
    l(name + '_Format')
      .replace(/\s*:?\s*%.*$/, '')
      .trim(),
  )}
  <label>
    <span>{label}</span>
    <RangeField
      {label}
      value={values[key(name)] ?? initial}
      range={{ min, max, step }}
      onchange={(value) => edit(name, value)}
      bare
    />
  </label>
{/snippet}

<Section title={l('Display_Header')}>
  {#each display as name (name)}{@render flag(name)}{/each}
</Section>
<Section title={l('Layer_Header')} tip={l('Layer_TT')}>
  <div role="group" aria-label={l('Layer_Header')}>
    {#each [0, 1] as layer (layer)}
      <Button
        aria-pressed={(values.MapEditor_FirstPerson_Layer ?? 0) === layer}
        primary={(values.MapEditor_FirstPerson_Layer ?? 0) === layer}
        onclick={() => prefs.set({ MapEditor_FirstPerson_Layer: layer })}
      >
        {t(layer ? 'MAP_Walk_High' : 'MAP_Walk_Low')}
      </Button>
    {/each}
  </div>
  {#each collision as name (name)}{@render flag(name)}{/each}
</Section>
<Section title={l('Player_Header')} tip={l('Player_Header_TT')}>
  {#each player as entry (entry[0])}{@render field(entry)}{/each}
</Section>
<Section title={l('Movement_Header')} tip={l('Movement_Header_TT')}>
  {#each movement as entry (entry[0])}{@render field(entry)}{/each}
  {@render flag('Slide_Not_Standable')}
  <Button onclick={reset}>{l('Player_Reset')}</Button>
</Section>

<style>
  label {
    display: grid;
    grid-template-columns: minmax(6rem, 1fr) minmax(5rem, 1fr);
    align-items: center;
    gap: 0.4rem;
    margin: 0.25rem 0;
  }
  [role='group'] {
    display: flex;
    gap: 0.4rem;
    margin-bottom: 0.3rem;
  }
</style>
