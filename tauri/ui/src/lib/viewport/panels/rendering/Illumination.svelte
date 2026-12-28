<!-- The light that was baked into the volumes of maps. -->
<script lang="ts">
  import { Combo, t, tooltip } from '$lib/kit'
  import Part from '../Part.svelte'
  import Row from '../Row.svelte'
  import SettingCheck from '../SettingCheck.svelte'
  import SettingNumber from '../SettingNumber.svelte'
  import { text, type About } from './about'
  import BorrowedMap from './BorrowedMap.svelte'
  import Extra from './Extra.svelte'

  const { about }: { about: About } = $props()

  /** What the shaders have room for. */
  const CAPACITY = 512
  const settings = $derived(about.settings)
  const light = $derived(about.light)
  const volumes = $derived(light?.volumes)
  const borrowed = $derived(light?.borrowed)
  const isFromMap = $derived(about.look?.isLitByMap ?? false)
  const isScaled = $derived(isFromMap || (settings.value?.Viewport_GI_Auto_Exposure ?? false))
  const follows = $derived(volumes?.follows)
  const isAlone = $derived(!!follows || !settings.value?.Viewport_GI_Bake_Blend)
  const bakes = { min: 0, max: 99, perUnit: 1 }
  const label = (key: string, ...args: unknown[]) => t(`VIEWPORT_Menubar_GI_${key}`, ...args)

  const automatic = $derived(text('Environment_Volume_Auto', borrowed?.usual ?? '-'))
  const choices = $derived([
    { value: '-1', label: automatic },
    ...(borrowed?.volumes ?? []).map(({ id, bakes, light }) => ({
      value: String(id),
      label: text('Environment_Volume_Entry', id, bakes, light),
    })),
  ])
</script>

<Part title={text('Section_Settings')} tip={text('Section_GI_Settings_TT')}>
  <SettingCheck {settings} name="Viewport_GI_Enable" text="VIEWPORT_Menubar_GI_Enable" />
  <SettingCheck
    {settings}
    name="Viewport_GI_Auto_Exposure"
    text="VIEWPORT_Menubar_GI_Auto_Exposure"
    disabled={isFromMap}
    tip={isFromMap ? label('Auto_Exposure_Map_TT') : label('Auto_Exposure_TT', about.look?.volumeExposure ?? 1)}
  />
  <SettingNumber
    {settings}
    name="Viewport_GI_Intensity"
    text="VIEWPORT_Menubar_GI_Intensity"
    range={isScaled ? { min: 0, max: 4, step: 0.01 } : { min: 0, max: 200, step: 0.5 }}
  />
  <SettingCheck {settings} name="Viewport_GI_Normalize_Reflections" text="VIEWPORT_Menubar_GI_Normalize_Reflections" />
</Part>
<Part title={text('Section_Bakes')} tip={text('Section_Bakes_TT')}>
  {#if follows}<p>{label('Bakes_Follow_Time', follows.from, follows.to, follows.amount)}</p>{/if}
  <SettingNumber
    {settings}
    name="Viewport_GI_Bake"
    text="VIEWPORT_Menubar_GI_Bake"
    range={bakes}
    disabled={!!follows}
  />
  <SettingCheck {settings} name="Viewport_GI_Bake_Blend" text="VIEWPORT_Menubar_GI_Bake_Blend" disabled={!!follows} />
  <SettingNumber
    {settings}
    name="Viewport_GI_Blend_Bake"
    text="VIEWPORT_Menubar_GI_Blend_Bake"
    range={bakes}
    disabled={isAlone}
  />
  <SettingNumber
    {settings}
    name="Viewport_GI_Blend_Ratio"
    text="VIEWPORT_Menubar_GI_Blend_Ratio"
    range={{ min: 0, max: 1, step: 0.01 }}
    disabled={isAlone}
  />
</Part>
{#if borrowed}
  <Part title={text('Section_Source')} tip={text('Section_Volume_Source_TT')}>
    <BorrowedMap {settings} {borrowed} />
    {const chosen = $derived(String(settings.value?.Viewport_Environment_Volume ?? -1))}
    <Row label={text('Environment_Volume')} tip={text('Environment_Volume_TT')}>
      <Combo
        value={choices.some(({ value }) => value === chosen) ? chosen : '-1'}
        options={choices}
        label={text('Environment_Volume')}
        onselect={(value) => settings.change({ Viewport_Environment_Volume: Number(value) })}
      />
    </Row>
    <SettingNumber
      {settings}
      name="Viewport_Environment_Volume_Size"
      text="VIEWPORT_Rendering_Environment_Volume_Size"
      range={{ min: 1, max: 500 }}
    />
  </Part>
{:else if volumes && (volumes.unlinked > 0 || volumes.skipped > 0)}
  <Part title={text('Section_Linking')} tip={text('Section_Linking_TT')}>
    <p>{label('Unlinked', volumes.unlinked, volumes.skipped)}</p>
  </Part>
{/if}
<Extra {settings} kind="Status">
  {#if borrowed}
    <p>
      {borrowed.map === null || borrowed.volume === null
        ? text('Environment_No_Volume')
        : text(
            about.look?.volumes ? 'Environment_Volume_Status' : 'Environment_Volume_Loading',
            borrowed.map,
            borrowed.volume,
            borrowed.bake,
          )}
    </p>
  {:else}
    {#each volumes?.maps ?? [] as { map, baked, boxes, linked } (map)}
      <p>{label('Map_Status', map, baked, settings.value?.Viewport_GI_Bake ?? 0, linked, boxes)}</p>
    {:else}
      <p>{label('No_Maps')}</p>
    {/each}
    <p {@attach tooltip(label('Shaded_Volumes_TT'))}>
      {label('Shaded_Volumes', about.look?.volumes ?? 0, CAPACITY)}
    </p>
  {/if}
</Extra>
