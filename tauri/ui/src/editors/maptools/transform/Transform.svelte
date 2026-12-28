<script lang="ts">
  import { Button, ErrorPanel, NumberField, Select, Tabs } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import type { Operation, Reset } from '../../../bindings/ed-maptools/transform'
  import { run, useMaps, useSelection } from '../../map/ui/shared.svelte'
  import { axes, discrete, l, move, numeric, title } from './shared'
  import Increments from './Increments.svelte'
  import NumberSetting from './NumberSetting.svelte'
  import Toggle from './Toggle.svelte'
  import Scramble from './Scramble.svelte'
  import Snap from './Snap.svelte'

  const { api, view } = useMaps()
  const selection = useSelection(api, () => view.view)
  const config = liveSettings()
  const cfg = $derived(config.value)
  const tabs = $derived(
    ['Translate', 'Rotate', 'Pull_To_Camera', 'Snap_To_Floor', 'Scramble', 'Reset_Transform'].map((id) => ({
      id,
      label: title(id),
    })),
  )
  let tab = $state('Translate')
  const disabled = $derived(!selection.value?.objects.length && l('Select'))
  const rotationAxis = $derived(cfg?.Toolbar_Set_Rotate ? 'Fixed' : cfg?.Toolbar_Rotate_Y ? 'Y' : 'X')
  function choose(value: string) {
    run(
      config.change({
        Toolbar_Rotate_X: value === 'X',
        Toolbar_Rotate_Y: value === 'Y',
        Toolbar_Set_Rotate: value === 'Fixed',
      }),
    )
  }
  function apply(action: Operation) {
    run(api.call('map/transform/change', { view: view.view, action }))
  }
  function clear(field: Reset) {
    run(api.call('map/transform/clear', { view: view.view, field }))
  }
</script>

{#if config.error}
  <ErrorPanel error={config.error} />
{:else if cfg}
  <div class="tool">
    <Tabs {tabs} selected={tab} onselect={(id) => (tab = id)} label={title('Transform')} />
    {#if tab === 'Translate'}
      <Increments {config} />
      <Toggle {config} field={discrete} label={l('Discrete')} />
      {#each axes as axis (axis)}
        <div class="row">
          {#each [false, true] as negative (negative)}
            <Button {disabled} onclick={() => apply(move(axis, negative, false))}>
              {l(negative ? 'Minus' : 'Plus', axis)}
            </Button>
          {/each}
        </div>
      {/each}
    {:else if tab === 'Rotate'}
      <Select
        label={l('RotationMode')}
        value={rotationAxis}
        options={[
          { value: 'X', label: l('Around', 'X') },
          { value: 'Y', label: l('Around', 'Y') },
          { value: 'Fixed', label: l('Fixed') },
        ]}
        onselect={choose}
      />
      <Toggle {config} field="Toolbar_Rotate_HandleAsSingleObject" label={l('Together')} />
      {#if rotationAxis === 'Fixed'}
        <div>{l('Radians')}</div>
        {#each axes as axis (axis)}
          <div class="field">
            <span>{axis}</span>
            <NumberField
              value={String(cfg.Toolbar_Rotate_FixedAngle[axis])}
              label={l('Angle', axis)}
              target={axis}
              oncommit={(v, k) =>
                config.change({ Toolbar_Rotate_FixedAngle: { ...cfg.Toolbar_Rotate_FixedAngle, [k]: numeric(v) } })}
            />
          </div>
        {/each}
        <Button primary {disabled} onclick={() => apply('Fixed')}>{l('SetAngle')}</Button>
      {:else}
        <Increments {config} turn />
        <div class="row">
          {#each [false, true] as negative (negative)}
            <Button {disabled} onclick={() => apply(move(rotationAxis === 'X' ? 'X' : 'Y', negative, true))}>
              {l(negative ? 'TurnMinus' : 'TurnPlus', rotationAxis)}
            </Button>
          {/each}
        </div>
      {/if}
      <Button {disabled} onclick={() => apply('Zero')}>{l('ResetRotation')}</Button>
    {:else if tab === 'Pull_To_Camera'}
      <span>{l('Distance')}</span>
      <NumberSetting {config} label={l('Distance')} field="Toolbar_Move_to_Camera_Offset" />
      <Button primary {disabled} onclick={() => apply('Pull')}>{l('Pull')}</Button>
    {:else if tab === 'Snap_To_Floor'}
      <Snap {config} selection={selection.value} />
    {:else if tab === 'Scramble'}
      <Scramble {config} />
      <Button primary {disabled} onclick={() => apply('Scramble')}>{l('ApplyScramble')}</Button>
    {:else}
      {#each ['Position', 'Rotation', 'Scale'] as field (field)}
        <Button {disabled} onclick={() => clear(field as Reset)}>{l('Reset' + field)}</Button>
      {/each}
    {/if}
  </div>
{/if}

<style>
  .tool {
    display: grid;
    gap: 0.45rem;
    grid-template-columns: minmax(0, 1fr);
  }
  .row,
  .field {
    display: grid;
    gap: 0.35rem;
    align-items: center;
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .field {
    grid-template-columns: 1.5rem minmax(0, 1fr);
  }
</style>
