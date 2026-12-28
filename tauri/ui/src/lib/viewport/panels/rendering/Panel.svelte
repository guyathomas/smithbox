<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { EmptyState, ErrorPanel, RangeField, t } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import type { ViewportId } from '../../../../bindings/sb-render/presenter'
  import CameraPanel from '../CameraPanel.svelte'
  import { changes, info } from '../commands.svelte'
  import Part from '../Part.svelte'
  import Row from '../Row.svelte'
  import SettingCheck from '../SettingCheck.svelte'
  import SettingNumber from '../SettingNumber.svelte'
  import * as controls from './controls'
  import { render, menu } from './controls'
  import Fields from './Fields.svelte'
  import GlobalLight from './GlobalLight.svelte'
  import Resolved from './Resolved.svelte'
  import Section from './Section.svelte'
  import Sources from './Sources.svelte'
  import Visibility from './Visibility.svelte'

  let { viewport }: { viewport: ViewportId } = $props()
  const settings = liveSettings()
  const project = useProject()
  const view = info(() => viewport)
  const loads = changes(() => viewport, 'Loads')
  const page = resource(() => project.call('map/viewport/rendering', viewport), {
    outdated: (event) => loads(event) || event.kind === 'settings-changed',
  })
  const meter = resource(() => project.call('map/viewport/meter', viewport), { outdated: () => false })
  // The meter and culled light counts describe the last GPU frame. They can
  // change with no project event, including after async loading settles.
  $effect(() => {
    let frame = 0
    const timer = setInterval(() => {
      if (document.hidden) return
      if (!meter.loading && settings.value?.Viewport_Rendering_Show_Status) meter.refresh()
      if (!page.loading && ++frame % 4 === 0) page.refresh()
    }, 500)
    return () => clearInterval(timer)
  })
  const error = $derived(settings.error ?? page.error ?? meter.error)
  const game = $derived(settings.value?.Viewport_Render_Mode === 1)
  const full = $derived(game && !view.value?.mapLightsOnly)
  const lit = $derived(full && !!settings.value?.Viewport_Map_Lighting && !!page.value?.file)
  const axes = ['X', 'Y', 'Z'] as const
</script>

{#snippet group(label: string, fields: controls.Field[], enabled = true)}
  <Part title={t(render('Section_' + label))}>
    <div class="fields" inert={!enabled}><Fields {settings} {fields} /></div>
  </Part>
{/snippet}

{#snippet lightingStatus()}
  {#if !settings.value?.Viewport_Map_Lighting}
    <p>{t(render('Map_Lighting_Disabled'))}</p>
  {:else if page.value?.file}
    <p>{t(menu('Map_Lighting_Map'), page.value.details.map ?? page.value.editor, page.value.file)}</p>
  {:else}
    <p>{t(menu('Map_Lighting_None'))}</p>
  {/if}
{/snippet}

<div class="panel">
  {#if error}<ErrorPanel {error} />{/if}
  {#if page.value && view.value && settings.value}
    {const data = $derived(page.value)}
    {const values = $derived(settings.value)}
    {const options = $derived(view.value)}
    <Fields {settings} fields={controls.mode} />
    {#if !full}
      <p>{t(menu('Setting_' + (game ? 'Map_Lights_Only' : 'Game_Mode_Only')))}</p>
    {/if}

    {#if options.mapLighting}
      <Section title={menu('Header_Map_Lighting')} open>
        <SettingCheck {settings} name="Viewport_Map_Lighting" text={menu('Map_Lighting_Enable')} />
        <Sources page={data} {settings} volumes={options.lightVolumes} />
        <Part title={t(render('Section_Settings'))}>
          <Fields {settings} fields={controls.lighting} />
          {#if !data.hasProbes}<Fields {settings} fields={controls.hemi} />{/if}
          {#if data.hasDol}<Fields {settings} fields={controls.lightmaps} />{/if}
        </Part>
        <Visibility {settings} section="Debug" active={values.Viewport_Lighting_Debug_View !== 0}>
          <Fields {settings} fields={controls.lightingDebug} />
        </Visibility>
        <Visibility {settings} section="Status">{@render lightingStatus()}</Visibility>
        <Resolved page={data} {viewport} {settings} />
      </Section>
    {/if}

    <Section title={menu('Header_Scene_Lighting')} open={!options.mapLighting}>
      <Part title={t(render('Section_Sun'))}>
        {#if lit}<p>{t(menu('Scene_Sun_From_Map'))}</p>{/if}
        <div class="fields" inert={lit}>
          {#each axes as axis (axis)}
            {const label = t(menu('Scene_Light_Direction')) + ' ' + axis}
            <Row {label} tip={t(menu('Scene_Light_Direction_TT'))}>
              <RangeField
                {label}
                value={values.Viewport_Scene_Light_Direction[axis]}
                range={{ min: -1, max: 1, step: 0.01 }}
                bare
                live
                onchange={(next) =>
                  settings.change({
                    Viewport_Scene_Light_Direction: { ...values.Viewport_Scene_Light_Direction, [axis]: next },
                  })}
              />
            </Row>
          {/each}
          <Fields {settings} fields={controls.sun} />
        </div>
      </Part>
      {@render group('Multipliers', controls.multipliers)}
      {@render group('Camera_Light', controls.camera)}
    </Section>

    {#if options.lightVolumes}
      <Section title={menu('Header_Global_Illumination')}>
        <GlobalLight page={data} {settings} {lit} />
      </Section>
    {/if}
    {#if options.editor === 'map' || options.editor === 'gparam'}
      <Section title={render('Tab_BTL_Lights')}>
        {@render group('Gathering', controls.btl)}
        <Part title={t(render('Section_Intensity'))}>
          {#if lit}
            <p>{t(render('BTL_Intensity_From_Map'))}</p>
          {:else}
            <SettingNumber
              {settings}
              name="Viewport_Light_Intensity_Scale"
              text="PREF_Viewport_Light_Intensity_Scale"
              range={{ min: 0.1, max: 50, step: 0.1 }}
            />
          {/if}
          {#if options.mapLightsOnly}
            <SettingNumber
              {settings}
              name="Viewport_Map_Lights_Only_Base_Scale"
              text={render('BTL_Base_Light')}
              range={{ min: 0, max: 1, step: 0.01 }}
            />
          {/if}
        </Part>
        <Visibility {settings} section="Status">
          <p>{t(render('BTL_Status'), data.shaded, data.inRange)}</p>
        </Visibility>
      </Section>
    {/if}

    <Section title={render('Tab_Shadows')}>
      <Fields {settings} fields={controls.shadows} />
      <Visibility {settings} section="Status">
        <p>
          {data.cascades.length
            ? t(render('Shadow_Active'), data.cascades.length, data.cascades.map((n) => n.toFixed(1)).join(', '))
            : t(render('Shadow_Inactive'))}
        </p>
      </Visibility>
    </Section>

    <Section title={render('Tab_Post_Effects')}>
      <Part title={t(render('Tab_Tone_Map'))}>
        <Fields {settings} fields={controls.tone} />
      </Part>
      <SettingCheck {settings} name="Viewport_Post_Effects" text={render('Post_Effects_Enable')} />
      {@render group('Image', controls.image, values.Viewport_Post_Effects)}
      {@render group('Anti_Aliasing', controls.aa, values.Viewport_Post_Effects)}
      {@render group('Atmosphere', controls.atmosphere, values.Viewport_Post_Effects)}
      {@render group('Surfaces', controls.surfaces, values.Viewport_Post_Effects)}
      <Visibility {settings} section="Debug" active={values.Viewport_Post_Surface_View !== 0}>
        <Fields {settings} fields={controls.surfaceView} />
      </Visibility>
      <Visibility {settings} section="Status">
        {#if options.mapLighting}{@render lightingStatus()}{/if}
        {#if meter.value && values.Viewport_Post_Auto_Exposure && values.Viewport_Post_Effects && full}
          {const { ev, target, meanLog } = $derived(meter.value)}
          <p>{t(render('Post_Auto_Exposure_Status'), meanLog.toFixed(2), ev.toFixed(2), target.toFixed(2))}</p>
        {/if}
        {#if data.rain}
          {const [[x, z], count] = $derived(data.rain)}
          <p>{t(render('Post_Wet_Rain_Mask_Status'), x.toFixed(1), z.toFixed(1), count)}</p>
        {/if}
      </Visibility>
      <Resolved page={data} {viewport} {settings} post />
    </Section>

    <Section title={menu('Header_Materials')}>
      {@render group('Animation', controls.animation, game)}
      {@render group('Surface_Features', controls.material, game)}
      {@render group('Shader_Types', controls.shader)}
      {@render group('Wind', controls.wind, game)}
      {@render group('Display', controls.display)}
    </Section>
    <Section title={menu('Header_Camera')}>
      <CameraPanel {viewport} />
    </Section>
  {:else if !error}
    <EmptyState title={t('VIEWPORT_Editor_Loading')} />
  {/if}
</div>

<style>
  .panel {
    min-width: 0;
    min-height: 0;
    overflow: auto;
    height: 100%;
    padding: 0.45rem;
    box-sizing: border-box;
    scrollbar-gutter: stable;
  }
  .fields {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
  .fields[inert] {
    opacity: 0.58;
  }
  p {
    margin: 0.25rem 0;
    color: var(--kit-muted);
  }
</style>
