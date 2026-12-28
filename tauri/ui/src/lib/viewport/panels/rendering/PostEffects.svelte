<!-- How the light becomes colours, and the effects over the picture. -->
<script lang="ts">
  import { tooltip } from '$lib/kit'
  import type { CheckKey } from '../keys'
  import Part from '../Part.svelte'
  import SettingCheck from '../SettingCheck.svelte'
  import SettingChoice from '../SettingChoice.svelte'
  import SettingNumber from '../SettingNumber.svelte'
  import { round, signed, text, type About } from './about'
  import Extra from './Extra.svelte'
  import Values from './Values.svelte'

  const { about }: { about: About } = $props()

  const settings = $derived(about.settings)
  const look = $derived(about.look)
  /** GPARAMs say what the effects are. */
  const hasEffects = $derived(!!about.light?.gparams)
  const isOff = $derived(!settings.value?.Viewport_Post_Effects)
  /** It can't be set as long as the other one is off. */
  const without = (name: CheckKey) => isOff || !settings.value?.[name]

  const options = (keys: string[], start: string) => keys.map((key, value) => ({ value, label: text(start + key) }))
  const surfaces = [
    'None',
    'Normals',
    'Roughness',
    'Specular',
    'Indirect',
    'Occlusion',
    'Reflection',
    'Screen_Reflections',
    'Glow',
  ]
</script>

<Part title={text('Tab_Tone_Map')} tip={text('Section_Tone_Map_TT')}>
  <SettingChoice
    {settings}
    name="Viewport_ToneMap"
    text="VIEWPORT_Rendering_Tone_Map"
    options={options(['Gparam', 'Clamp', 'Reinhard', 'Filmic'], 'Tone_Map_')}
  />
  <SettingNumber
    {settings}
    name="Viewport_ToneMap_Exposure"
    text="VIEWPORT_Rendering_Tone_Map_Exposure"
    range={{ min: 0, max: 4, step: 0.01 }}
  />
  <SettingNumber
    {settings}
    name="Viewport_ToneMap_White_Point"
    text="VIEWPORT_Rendering_Tone_Map_White_Point"
    range={{ min: 0.5, max: 8, step: 0.01 }}
  />
</Part>
{#if hasEffects}
  <Part title={text('Tab_Post_Effects')} tip={text('Section_Post_Effects_TT')}>
    <SettingCheck {settings} name="Viewport_Post_Effects" text="VIEWPORT_Rendering_Post_Effects_Enable" />
  </Part>
  <Part title={text('Section_Image')} tip={text('Section_Image_TT')}>
    <SettingCheck
      {settings}
      name="Viewport_Post_Auto_Exposure"
      text="VIEWPORT_Rendering_Post_Auto_Exposure_Enable"
      disabled={isOff}
    />
    <SettingCheck {settings} name="Viewport_Post_Bloom" text="VIEWPORT_Rendering_Post_Bloom_Enable" disabled={isOff} />
    <SettingNumber
      {settings}
      name="Viewport_Post_Bloom_Strength"
      text="VIEWPORT_Rendering_Post_Bloom_Strength"
      range={{ min: 0, max: 2, step: 0.01 }}
      disabled={without('Viewport_Post_Bloom')}
    />
    <SettingCheck {settings} name="Viewport_Post_Glow" text="VIEWPORT_Rendering_Post_Glow_Enable" disabled={isOff} />
    <SettingNumber
      {settings}
      name="Viewport_Post_Glow_Strength"
      text="VIEWPORT_Rendering_Post_Glow_Strength"
      range={{ min: 0, max: 2, step: 0.01 }}
      disabled={without('Viewport_Post_Glow')}
    />
    <SettingCheck
      {settings}
      name="Viewport_Post_Color_Grading"
      text="VIEWPORT_Rendering_Post_Color_Grading_Enable"
      disabled={isOff}
    />
  </Part>
  <Part title={text('Section_Anti_Aliasing')} tip={text('Section_Anti_Aliasing_TT')}>
    <SettingCheck {settings} name="Viewport_Post_Taa" text="VIEWPORT_Rendering_Post_Taa_Enable" disabled={isOff} />
    <SettingCheck {settings} name="Viewport_Post_Fxaa" text="VIEWPORT_Rendering_Post_Fxaa_Enable" disabled={isOff} />
  </Part>
  <Part title={text('Section_Atmosphere')} tip={text('Section_Atmosphere_TT')}>
    {const isClear = $derived(without('Viewport_Post_Volumetric_Fog'))}
    <SettingCheck
      {settings}
      name="Viewport_Post_Volumetric_Fog"
      text="VIEWPORT_Rendering_Post_Volumetric_Fog_Enable"
      disabled={isOff}
    />
    <SettingNumber
      {settings}
      name="Viewport_Post_Fog_Density_Scale"
      text="VIEWPORT_Rendering_Post_Fog_Density_Scale"
      range={{ min: 0, max: 2, step: 0.01 }}
      disabled={isClear}
    />
    <SettingCheck
      {settings}
      name="Viewport_Post_Fog_Shadows"
      text="VIEWPORT_Rendering_Post_Fog_Shadows_Enable"
      disabled={isClear}
    />
    <SettingCheck
      {settings}
      name="Viewport_Post_Fog_Local_Lights"
      text="VIEWPORT_Rendering_Post_Fog_Local_Lights_Enable"
      disabled={isClear}
    />
    <SettingCheck
      {settings}
      name="Viewport_Post_Fog_Transparents"
      text="VIEWPORT_Rendering_Post_Fog_Transparents_Enable"
      disabled={isClear}
    />
    <SettingCheck
      {settings}
      name="Viewport_Post_Light_Shafts"
      text="VIEWPORT_Rendering_Post_Light_Shafts_Enable"
      disabled={isOff}
    />
  </Part>
  <Part title={text('Section_Surfaces')} tip={text('Section_Surfaces_TT')}>
    <SettingCheck {settings} name="Viewport_Post_Wet" text="VIEWPORT_Rendering_Post_Wet_Enable" disabled={isOff} />
    <SettingCheck
      {settings}
      name="Viewport_Post_Wet_Rain_Mask"
      text="VIEWPORT_Rendering_Post_Wet_Rain_Mask_Enable"
      disabled={without('Viewport_Post_Wet')}
    />
    <SettingCheck {settings} name="Viewport_Post_Ssao" text="VIEWPORT_Rendering_Post_Ssao_Enable" disabled={isOff} />
    <SettingNumber
      {settings}
      name="Viewport_Post_Ssao_Strength"
      text="VIEWPORT_Rendering_Post_Ssao_Strength"
      range={{ min: 0, max: 2, step: 0.01 }}
      disabled={without('Viewport_Post_Ssao')}
    />
    <SettingCheck {settings} name="Viewport_Post_Ssr" text="VIEWPORT_Rendering_Post_Ssr_Enable" disabled={isOff} />
    <SettingNumber
      {settings}
      name="Viewport_Post_Ssr_Strength"
      text="VIEWPORT_Rendering_Post_Ssr_Strength"
      range={{ min: 0, max: 1, step: 0.01 }}
      disabled={without('Viewport_Post_Ssr')}
    />
  </Part>
  <Extra {settings} kind="Debug" isOn={!!settings.value?.Viewport_Post_Surface_View}>
    <SettingChoice
      {settings}
      name="Viewport_Post_Surface_View"
      text="VIEWPORT_Rendering_Post_Surface_View"
      options={options(surfaces, 'Post_Surface_View_')}
      disabled={isOff}
    />
  </Extra>
{/if}
<Extra {settings} kind="Status">
  {#if look}
    <p>{text('Tone_Map_Active', look.toneMap, look.whitePoint)}</p>
    {#if hasEffects}
      <p>
        {look.effects.length > 0
          ? text('Post_Effects_Active', look.effects.join(', '))
          : text('Post_Effects_None_Active')}
      </p>
      {#if look.exposure}
        {const { mean, now, target } = $derived(look.exposure)}
        <p {@attach tooltip(text('Post_Auto_Exposure_Status_TT'))}>
          {text('Post_Auto_Exposure_Status', round(mean, 2), signed(now), signed(target))}
        </p>
      {/if}
      {#if look.rain}
        <p {@attach tooltip(text('Post_Wet_Rain_Mask_Status_TT'))}>
          {text('Post_Wet_Rain_Mask_Status', round(look.rain.x, 0), round(look.rain.z, 0), look.rain.drawn)}
        </p>
      {/if}
    {/if}
  {/if}
</Extra>
{#if hasEffects && about.light}
  <Extra {settings} kind="Resolved_Values"><Values light={about.light} what="effects" /></Extra>
{/if}
