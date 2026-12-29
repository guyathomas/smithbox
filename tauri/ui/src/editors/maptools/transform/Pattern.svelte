<script lang="ts">
  import { Select } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import { run } from '../../map/ui/shared.svelte'
  import { axes, l } from './shared'
  import Toggle from './Toggle.svelte'
  import NumberSetting from './NumberSetting.svelte'
  let { config }: { config: LiveSettings } = $props()
  const modes = ['Group', 'Line', 'Circle', 'Square'] as const
  const cfg = $derived(config.value)
  const mode = $derived(
    cfg?.Replicator_Mode_Square
      ? 'Square'
      : cfg?.Replicator_Mode_Circle
        ? 'Circle'
        : cfg?.Replicator_Mode_Line
          ? 'Line'
          : 'Group',
  )
  function select(value: string) {
    run(
      config.change({
        Replicator_Mode_Group: value === 'Group',
        Replicator_Mode_Line: value === 'Line',
        Replicator_Mode_Circle: value === 'Circle',
        Replicator_Mode_Square: value === 'Square',
        Replicator_Mode_Box: false,
        Replicator_Mode_Sphere: false,
      }),
    )
  }
</script>

<Select
  label={l('Pattern')}
  value={mode}
  options={modes.map((value) => ({ value, label: l(value) }))}
  onselect={select}
/>
{#if mode === 'Group' || mode === 'Line'}
  <span>{l('Copies')}</span>
  <NumberSetting {config} label={l('Copies')} field={`Replicator_${mode}_Clone_Amount`} integer min={1} />
  {#if mode === 'Line'}
    <span>{l('Spacing')}</span>
    <NumberSetting {config} label={l('Spacing')} field="Replicator_Line_Position_Offset" integer />
    <div>
      {#each axes as axis (axis)}
        <Toggle {config} field={`Replicator_Line_Position_Offset_Axis_${axis}`} label={axis} />
      {/each}
    </div>
    <Toggle {config} field="Replicator_Line_Offset_Direction_Flipped" label={l('Flip')} />
  {/if}
{:else if mode === 'Circle'}
  <span>{l('Copies')}</span>
  <NumberSetting {config} field="Replicator_Circle_Size" label={l('Copies')} integer min={1} />
  <span>{l('Radius')}</span>
  <NumberSetting {config} field="Replicator_Circle_Radius" label={l('Radius')} min={0} />
{:else}
  <span>{l('PerSide')}</span>
  <NumberSetting {config} field="Replicator_Square_Size" label={l('PerSide')} integer min={2} />
  {#each ['Width', 'Depth'] as dimension (dimension)}
    <span>{l(dimension)}</span>
    <NumberSetting
      {config}
      field={dimension === 'Width' ? 'Replicator_Square_Width' : 'Replicator_Square_Depth'}
      label={l(dimension)}
      min={0}
    />
  {/each}
{/if}
{#if mode !== 'Group'}
  <Toggle {config} field="Replicator_Apply_Scramble_Configuration" label={l('UseScramble')} />
{:else}
  <span>{l('GroupHint')}</span>
{/if}

<style>
  div {
    display: flex;
    gap: 0.6rem;
  }
</style>
