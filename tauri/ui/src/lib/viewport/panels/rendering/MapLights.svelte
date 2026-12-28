<!-- The lights that are placed in maps (BTL). -->
<script lang="ts">
  import { t } from '$lib/kit'
  import Part from '../Part.svelte'
  import SettingCheck from '../SettingCheck.svelte'
  import SettingNumber from '../SettingNumber.svelte'
  import { text, type About } from './about'
  import Extra from './Extra.svelte'

  const { about }: { about: About } = $props()

  /** What the shaders have room for. */
  const CAPACITY = 1024
  const settings = $derived(about.settings)
  const isNear = $derived(settings.value?.Viewport_BTL_Lights_Near_Camera ?? false)
  const isFromMap = $derived(about.look?.isLitByMap ?? false)
</script>

<Part title={text('Section_Gathering')} tip={text('Section_Gathering_TT')}>
  <SettingCheck {settings} name="Viewport_BTL_Lights_Near_Camera" text="VIEWPORT_Rendering_BTL_Near_Camera" />
  <SettingNumber
    {settings}
    name="Viewport_BTL_Light_Radius"
    text="VIEWPORT_Rendering_BTL_Radius"
    range={{ min: 1, max: 1000 }}
    disabled={!isNear}
  />
  <SettingCheck
    {settings}
    name="Viewport_BTL_Light_Use_Enable_Distance"
    text="VIEWPORT_Rendering_BTL_Enable_Distance"
    disabled={!isNear}
  />
  <SettingNumber
    {settings}
    name="Viewport_BTL_Light_Max_Count"
    text="VIEWPORT_Rendering_BTL_Max_Count"
    range={{ min: 0, max: CAPACITY, perUnit: 1 }}
  />
  <SettingCheck {settings} name="Viewport_Light_Clusters" text="VIEWPORT_Rendering_Light_Clusters" />
</Part>
<Part title={text('Section_Intensity')} tip={text('Section_Intensity_TT')}>
  {#if isFromMap}<p>{text('BTL_Intensity_From_Map')}</p>{/if}
  <SettingNumber
    {settings}
    name="Viewport_Light_Intensity_Scale"
    text="PREF_Viewport_Light_Intensity_Scale"
    range={{ min: 0.1, max: 50, step: 0.1 }}
    disabled={isFromMap}
  />
  {#if about.info.mapLightsOnly}
    <SettingNumber
      {settings}
      name="Viewport_Map_Lights_Only_Base_Scale"
      text="VIEWPORT_Rendering_BTL_Base_Light"
      range={{ min: 0, max: 1, step: 0.01 }}
    />
  {/if}
</Part>
<Extra {settings} kind="Status">
  <p>{t('VIEWPORT_Rendering_BTL_Near', about.look?.lights ?? 0)}</p>
</Extra>
