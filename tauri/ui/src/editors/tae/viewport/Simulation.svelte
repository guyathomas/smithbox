<script lang="ts">
  import { Button, Checkbox, NumberField, RangeField, Section, Select, t } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import { run } from '../ui/shared.svelte'
  import { useTransport } from './transport.svelte'
  import Spells from './Spells.svelte'

  const words = (name: string, ...values: unknown[]) => t('TAE_SimulationTool_' + name, ...values)
  const switches = [
    ['TimeActEditor_Sim_Speed_Events', 'Speed_Events'],
    ['TimeActEditor_Sim_State_Info', 'State_Info'],
    ['TimeActEditor_Sim_Model_Masks', 'Model_Masks'],
    ['TimeActEditor_Sim_Weapons', 'Weapons'],
    ['TimeActEditor_Sim_Turning', 'Turning'],
    ['TimeActEditor_Sim_Rumble_Cam', 'Rumble_Cam'],
    ['TimeActEditor_Sim_Magic', 'Magic'],
    ['TimeActEditor_Sim_Additive_Anims', 'Additive_Anims'],
    ['TimeActEditor_Sim_Blending', 'Blending'],
    ['TimeActEditor_Blend_On_Animation_Change', 'Blend_On_Change'],
    ['TimeActEditor_Sim_Opacity', 'Opacity'],
    ['TimeActEditor_Assume_SpEffects', 'Assume_SpEffects'],
  ] as const
  const scale = [
    ['TimeActEditor_Root_Motion_Scale_Ground', 'Ground'],
    ['TimeActEditor_Root_Motion_Scale_Up', 'Up'],
    ['TimeActEditor_Root_Motion_Scale_Turn', 'Turn'],
  ] as const
  const styles = [
    ['1', 'One_Hand'],
    ['3', 'Right_Both'],
    ['2', 'Left_Both'],
  ] as const
  const options = $derived(styles.map(([value, key]) => ({ value, label: words('Weapon_Style_' + key) })))
  const settings = settingsOf([
    ...switches.map(([key]) => key),
    ...scale.map(([key]) => key),
    'TimeActEditor_Weapon_Style',
    'TimeActEditor_Sim_Behavior_Layers',
    'TimeActEditor_Apply_Root_Motion',
    'TimeActEditor_Turn_Target_Angle',
  ])
  const values = $derived(settings.values)
  const current = useTransport()
  const active = $derived(current.active)
  const picture = $derived(active?.picture)
  const status = $derived(active?.status)
  const behavior = $derived(picture?.behavior)
  const reset = () =>
    settings.set({
      TimeActEditor_Root_Motion_Scale_Ground: 1,
      TimeActEditor_Root_Motion_Scale_Up: 1,
      TimeActEditor_Root_Motion_Scale_Turn: 1,
    })
  function variable(name: string, text: string) {
    const value = Number(text)
    if (!text.trim() || !Number.isFinite(value)) throw new Error(t('PROPS_Invalid_Number', text))
    return active?.choose({ kind: 'Variable', name, value })
  }
</script>

<div class="simulation">
  <p>{words('Hint')}</p>
  <Section title={words('Simulations_Header')}>
    {#each switches as [key, text] (key)}
      <Checkbox checked={values[key] ?? false} tip={words(text + '_TT')} onchange={(on) => settings.set({ [key]: on })}>
        {words(text)}
      </Checkbox>
    {/each}
    {#if status}
      {#if status.opacity < 1}<p>{words('Opacity_Status', Math.round(status.opacity * 100))}</p>{/if}
      {#if status.blend > 0}<p>{words('Blend_Status', Math.round(status.blend * 100))}</p>{/if}
      {#if status.overlays > 0}<p>{words('Additive_Status', status.overlays)}</p>{/if}
      {#if status.speedEvent !== null}<p>{words('Speed_Events')} · {status.rate.toFixed(2)}×</p>{/if}
    {/if}
  </Section>
  <Section title={words('Weapon_Style_Header')}>
    <Select
      {options}
      value={String(values.TimeActEditor_Weapon_Style ?? 1)}
      label={words('Weapon_Style_Header')}
      onselect={(choice) => settings.set({ TimeActEditor_Weapon_Style: Number(choice) })}
    />
    {#if status && status.style !== values.TimeActEditor_Weapon_Style}
      <p>{words('Weapon_Style_Now', options.find((o) => o.value === String(status?.style))?.label ?? status.style)}</p>
    {/if}
  </Section>
  <Section title={words('Turn_Header')}>
    <div class="field">
      <span>{words('Turn_Target')}</span>
      <RangeField
        label={words('Turn_Target')}
        range={{ min: -180, max: 180, step: 1 }}
        value={values.TimeActEditor_Turn_Target_Angle ?? 0}
        onchange={(value) => settings.set({ TimeActEditor_Turn_Target_Angle: value })}
        live
        bare
      />
    </div>
    <p>{status?.turning ? words('Turn_Status', Math.round(status.turn)) : words('Turn_None')}</p>
  </Section>
  <Section title={words('Behavior_Header')}>
    <Checkbox
      checked={values.TimeActEditor_Sim_Behavior_Layers ?? true}
      tip={words('Behavior_Layers_TT')}
      onchange={(on) => settings.set({ TimeActEditor_Sim_Behavior_Layers: on })}
    >
      {words('Behavior_Layers')}
    </Checkbox>
    {#if values.TimeActEditor_Sim_Behavior_Layers}
      {#if behavior && active}
        <p>{words('Behavior_Path', behavior.source, behavior.path)}</p>
        {#each behavior.layers as layer}
          <p>
            {layer.animation} ({Math.round(layer.weight * 100)}%) {layer.under ? words('Behavior_Under') : ''}
            {layer.masked ? words('Behavior_Masked') : ''}
            {layer.loaded ? '' : words('Behavior_No_Clip')} · {layer.label}
          </p>
        {:else}<p>{words('Behavior_No_Layers')}</p>{/each}
        {#if behavior.variables.length}
          <Section title={words('Behavior_Variables')} tip={words('Behavior_Variables_TT')}>
            {#each behavior.variables as [name, value] (name)}
              <div class="field">
                <span>{name}</span><NumberField
                  label={name}
                  value={String(value)}
                  oncommit={(text) => variable(name, text)}
                />
              </div>
            {/each}
            {#if behavior.modified}<Button onclick={() => active && run(active.choose({ kind: 'ResetVariables' }))}>
                {words('Behavior_Reset')}
              </Button>{/if}
          </Section>
        {/if}
      {:else if picture?.animation}<p>{words('Behavior_None')}</p>{/if}
    {/if}
  </Section>
  <Section title={words('Root_Motion_Header')}>
    {#each scale as [key, label] (key)}
      <div class="field">
        <span>{words('Root_Motion_' + label)}</span>
        <RangeField
          label={words('Root_Motion_' + label)}
          range={{ min: 0, max: 3, step: 0.01, perUnit: 100 }}
          value={values[key] ?? 1}
          onchange={(value) => settings.set({ [key]: value })}
          live
          bare
        />
      </div>
    {/each}
    <Button onclick={reset}>{words('Root_Motion_Reset')}</Button>
    {#if !values.TimeActEditor_Apply_Root_Motion}<p>{words('Root_Motion_Off')}</p>{/if}
  </Section>
  <Spells />
  <Section title={words('States_Header')} tip={words('States_Header_TT')}>
    {#if !values.TimeActEditor_Sim_State_Info}<p>{words('States_Off')}</p>
    {:else if active && picture?.states.length}
      {#each picture.states as [id, label] (id)}
        <Checkbox
          checked={!status?.disabled.includes(id)}
          onchange={(enabled) => active?.send({ kind: 'State', id, enabled })}
        >
          {label}
        </Checkbox>
      {/each}
      <Button tip={words('States_Enable_All_TT')} onclick={() => active?.send({ kind: 'EnableStates' })}>
        {words('States_Enable_All')}
      </Button>
    {:else if picture?.animation}<p>{words('States_None')}</p>{/if}
  </Section>
</div>

<style>
  .simulation {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.5rem;
    height: 100%;
    overflow: auto;
    box-sizing: border-box;
    overflow-wrap: anywhere;
  }
  .field {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(5rem, 1fr);
    gap: 0.5rem;
    align-items: center;
  }
  p {
    margin: 0.15rem 0;
    color: var(--kit-muted);
  }
</style>
