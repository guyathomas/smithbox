<script lang="ts">
  import { Combo, t } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import type { Page } from '../../../../bindings/ed-map/scene'
  import Part from '../Part.svelte'
  import Row from '../Row.svelte'
  import SettingCheck from '../SettingCheck.svelte'
  import SettingNumber from '../SettingNumber.svelte'
  import Fields from './Fields.svelte'
  import Visibility from './Visibility.svelte'
  import { render, menu, bakes } from './controls'

  let { settings, page, lit }: { settings: LiveSettings; page: Page; lit: boolean } = $props()
  const details = $derived(page.details)
  const preview = $derived(page.editor !== 'map' && page.editor !== 'gparam')
  const follow = $derived(
    page.game === 'ER' && settings.value?.Viewport_Map_Lighting && settings.value.Viewport_Map_Lighting_Follow_Bakes,
  )
</script>

{#if settings.value}
  {const values = $derived(settings.value)}
  <SettingCheck {settings} name="Viewport_GI_Enable" text={menu('GI_Enable')} />
  {#if values.Viewport_GI_Enable}
    {#if preview}
      <Row label={t(render('Environment_Volume'))} tip={t(render('Environment_Volume_TT'))}>
        <Combo
          label={t(render('Environment_Volume'))}
          value={String(values.Viewport_Environment_Volume)}
          disabled={!details.volumes.length}
          options={[
            { value: '-1', label: t(render('Environment_Volume_Auto'), details.median ?? '—') },
            ...details.volumes.map((id) => ({ value: String(id), label: String(id).padStart(4, '0') })),
          ]}
          onselect={(value) => settings.change({ Viewport_Environment_Volume: Number(value) })}
        />
      </Row>
      <SettingNumber
        {settings}
        name="Viewport_Environment_Volume_Size"
        text={render('Environment_Volume_Size')}
        range={{ min: 1, max: 500, step: 1 }}
        late
      />
    {/if}
    <SettingCheck {settings} name="Viewport_GI_Auto_Exposure" text={menu('GI_Auto_Exposure')} />
    <SettingNumber
      {settings}
      name="Viewport_GI_Intensity"
      text={menu('GI_Intensity')}
      range={{ min: 0, max: values.Viewport_GI_Auto_Exposure || lit ? 4 : 200, step: 0.01 }}
    />
    <SettingCheck {settings} name="Viewport_GI_Normalize_Reflections" text={menu('GI_Normalize_Reflections')} />
    {#if !page.hasProbes}
      <Part title={t(render('Section_Bakes'))}>
        {#if follow && details.bakes}
          <div>{t(menu('GI_Bakes_Follow_Time'), ...details.bakes)}</div>
        {/if}
        <div class="controls" inert={follow}>
          <Fields fields={bakes} {settings} />
        </div>
      </Part>
    {/if}
    <Visibility {settings} section="Status">
      {#if preview}
        {#if details.bakes}
          <div>
            {t(
              render(page.volumeCount ? 'Environment_Volume_Status' : 'Environment_Volume_Loading'),
              details.map ?? '—',
              details.volume ?? '—',
              details.bakes[0],
            )}
          </div>
        {:else}
          <div>{t(render('Environment_No_Volume'))}</div>
        {/if}
      {/if}
      <div>{t(menu('GI_Shaded_Volumes'), page.volumeCount, 512)}</div>
      {#if page.autoExposure !== null}
        <div>{t(menu('GI_Auto_Exposure'))} · {page.autoExposure.toFixed(3)}</div>
      {/if}
    </Visibility>
  {/if}
{/if}

<style>
  .controls {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
  .controls[inert] {
    opacity: 0.58;
  }
</style>
