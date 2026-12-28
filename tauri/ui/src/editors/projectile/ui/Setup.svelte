<script lang="ts">
  import { Button, Checkbox, RangeField, Section, Select } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import type { SetupFields } from '../../../bindings/ed-projectile/projectile_sim'
  import { reroll } from './controls'
  import { l } from './shared.svelte'

  const { setup }: { setup: SetupFields } = $props()
  const numbers = [
    'ProjectileEditor_LaunchHeight',
    'ProjectileEditor_EmitHeight',
    'ProjectileEditor_FixedEmitRadius',
    'ProjectileEditor_BehindTargetHeight',
    'ProjectileEditor_BehindTargetDistance',
    'ProjectileEditor_WallDistance',
    'ProjectileEditor_WallWidth',
    'ProjectileEditor_WallHeight',
    'ProjectileEditor_TargetRadius',
    'ProjectileEditor_TargetSpeed',
    'ProjectileEditor_TargetRange',
    'ProjectileEditor_EmitterDuration',
    'ProjectileEditor_DistanceScale',
  ] as const
  const switches = [
    'ProjectileEditor_SimulateTarget',
    'ProjectileEditor_GroundCollision',
    'ProjectileEditor_SimulateWall',
    'ProjectileEditor_UseEnemyAttacks',
    'ProjectileEditor_DistanceUpEffect',
  ] as const
  const prefs = settingsOf([
    ...numbers,
    ...switches,
    'ProjectileEditor_Orientation',
    'ProjectileEditor_Surface',
    'ProjectileEditor_TargetMotion',
    'ProjectileEditor_TargetPosition',
    'ProjectileEditor_Seed',
  ])
  const values = $derived(prefs.values)
  const target = $derived(values.ProjectileEditor_TargetPosition ?? { X: 5, Y: 1.5, Z: 15 })
  const options = (key: string, items: string[]) =>
    items.map((item, index) => ({ value: String(index), label: l(key + '_' + item) }))
  function coordinate(axis: 'X' | 'Y' | 'Z', value: number) {
    return prefs.set({ ProjectileEditor_TargetPosition: { ...target, [axis]: value } })
  }
</script>

{#snippet num(
  label: string,
  key: (typeof numbers)[number],
  fallback: number,
  min: number,
  max: number,
  step = 0.1,
  unit = 'm',
  tip?: string,
)}
  <div class="pair" title={tip ? l(tip + '_TT') : undefined}>
    <span>{l(label)}{unit ? ' (' + unit + ')' : ''}</span>
    <RangeField
      label={l(label)}
      value={values[key] ?? fallback}
      bare
      range={{ min, max, step, perUnit: 1 / step }}
      onchange={(v) => prefs.set({ [key]: v })}
    />
  </div>
{/snippet}
{#snippet axis(name: 'X' | 'Y' | 'Z', label: string)}
  <div class="pair">
    <span>{l('Target_' + label)} (m)</span>
    <RangeField
      label={l('Target_' + label)}
      value={target[name]}
      bare
      range={{ min: name === 'Y' ? -50 : -200, max: 200, step: 0.1, perUnit: 10 }}
      onchange={(v) => coordinate(name, v)}
    />
  </div>
{/snippet}
{#snippet toggle(label: string, key: (typeof switches)[number])}
  <Checkbox checked={values[key] ?? false} tip={l(label + '_TT')} onchange={(v) => prefs.set({ [key]: v })}>
    {l(label)}
  </Checkbox>
{/snippet}
<Section title={l('Header_Setup')}>
  {@render num('Launch_Height', 'ProjectileEditor_LaunchHeight', 1.5, 0, 20)}
  {@render num('Emit_Height', 'ProjectileEditor_EmitHeight', 1, 0, 5, 0.1, 'm', 'Emit_Height')}
  {#if setup.fixedEmitRadius}{@render num(
      'Fixed_Emit_Radius',
      'ProjectileEditor_FixedEmitRadius',
      6,
      0,
      30,
      0.1,
      'm',
      'Fixed_Emit_Radius',
    )}{/if}
  <div class="pair">
    <span>{l('Cast_Orientation')}</span>
    <Select
      label={l('Cast_Orientation')}
      tip={l('Cast_Orientation_TT')}
      options={options('Orientation', ['Forward', 'Down', 'Up'])}
      value={String(values.ProjectileEditor_Orientation ?? 0)}
      onselect={(v) => prefs.set({ ProjectileEditor_Orientation: Number(v) })}
    />
  </div>
  {#if setup.emitterDuration}{@render num(
      'Emitter_Duration',
      'ProjectileEditor_EmitterDuration',
      0,
      0,
      10,
      0.01,
      's',
      'Emitter_Duration',
    )}{/if}
  {#if setup.distanceScale}{@render num(
      'Distance_Scale',
      'ProjectileEditor_DistanceScale',
      1,
      0.1,
      3,
      0.01,
      '',
      'Distance_Scale',
    )}{/if}
  {#if setup.distanceUpEffect}{@render toggle('Distance_Up_Effect', 'ProjectileEditor_DistanceUpEffect')}{/if}
  <Button
    icon="Random"
    tip={l('Reroll_TT')}
    onclick={() => prefs.set({ ProjectileEditor_Seed: reroll(values.ProjectileEditor_Seed) })}
  >
    {l('Reroll')}
  </Button>
  {@render toggle('Enemy_Attacks', 'ProjectileEditor_UseEnemyAttacks')}
  {@render toggle('Ground_Collision', 'ProjectileEditor_GroundCollision')}
  {@render toggle('Simulate_Wall', 'ProjectileEditor_SimulateWall')}
  {#if values.ProjectileEditor_SimulateWall}
    {@render num('Wall_Distance', 'ProjectileEditor_WallDistance', 10, 0.5, 100)}
    {@render num('Wall_Width', 'ProjectileEditor_WallWidth', 12, 1, 50)}
    {@render num('Wall_Height', 'ProjectileEditor_WallHeight', 8, 1, 50)}
  {/if}
  {#if values.ProjectileEditor_GroundCollision || values.ProjectileEditor_SimulateWall}
    <Select
      label={l('Surface_TT')}
      tip={l('Surface_TT')}
      options={[
        { value: '0', label: l('Surface_Map') },
        { value: '2', label: l('Surface_Water') },
      ]}
      value={String(values.ProjectileEditor_Surface ?? 0)}
      onselect={(v) => prefs.set({ ProjectileEditor_Surface: Number(v) })}
    />
  {/if}
  {@render toggle('Simulate_Target', 'ProjectileEditor_SimulateTarget')}
  {#if values.ProjectileEditor_SimulateTarget}
    {@render axis('X', 'Right')}
    {@render axis('Y', 'Height')}
    {@render axis('Z', 'Forward')}
    {@render num('Target_Radius', 'ProjectileEditor_TargetRadius', 0.5, 0.1, 10)}
    <div class="pair">
      <span>{l('Target_Motion')}</span>
      <Select
        label={l('Target_Motion')}
        tip={l('Target_Motion_TT')}
        options={options('Motion', ['Still', 'Strafe', 'Advance', 'Circle'])}
        value={String(values.ProjectileEditor_TargetMotion ?? 0)}
        onselect={(v) => prefs.set({ ProjectileEditor_TargetMotion: Number(v) })}
      />
    </div>
    {#if values.ProjectileEditor_TargetMotion}
      {@render num('Target_Speed', 'ProjectileEditor_TargetSpeed', 5, 0.5, 30, 0.1, 'm/s')}
      {@render num('Target_Range', 'ProjectileEditor_TargetRange', 5, 0.5, 30)}
    {/if}
    {@render num('Behind_Target_Height', 'ProjectileEditor_BehindTargetHeight', 8, 0, 30, 0.1, 'm', 'Behind_Target')}
    {@render num(
      'Behind_Target_Distance',
      'ProjectileEditor_BehindTargetDistance',
      2,
      0,
      30,
      0.1,
      'm',
      'Behind_Target',
    )}
  {/if}
</Section>

<style>
  .pair {
    display: grid;
    align-items: center;
    gap: 0.5rem;
    grid-template-columns: minmax(0, 1fr) minmax(6rem, 0.8fr);
    margin: 0.18rem 0;
  }
</style>
