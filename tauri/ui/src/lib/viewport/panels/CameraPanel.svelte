<!-- How the camera of a viewport looks at the scene. A section of an editor's tools. C#: ViewportCameraTool. -->
<script lang="ts">
  import { Button, Checkbox, Select, t } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import { keyText } from '$lib/shell'
  import type { ViewportId } from '../../../bindings/sb-render/presenter'
  import type { ViewMode } from '../../../bindings/sb-render/viewport_ui'
  import type { KeybindId } from '../../../bindings/sb-settings/settings'
  import CameraNumber from './CameraNumber.svelte'
  import { liveCamera } from './commands.svelte'
  import Part from './Part.svelte'
  import SettingCheck from './SettingCheck.svelte'
  import SettingNumber from './SettingNumber.svelte'

  interface Props {
    viewport: ViewportId
  }

  const { viewport }: Props = $props()

  const settings = liveSettings()
  const camera = liveCamera(() => viewport)

  const modes: ViewMode[] = ['Perspective', 'Orthographic', 'Oblique']
  const views = ['Top', 'Bottom', 'Front', 'Back', 'Right', 'Left'] as const
  const presets = ['Cabinet', 'Cavalier', 'Plan'] as const
  const speeds = [
    ['speedSlow', 'Slow'],
    ['speedNormal', 'Normal'],
    ['speedFast', 'Fast'],
  ] as const

  const speed = { min: 0.1, max: 9999, relative: true }
  const clip = { min: -1_000_000, max: 1_000_000, step: 10 }
  const distance = $derived({
    min: -100_000,
    max: 100_000,
    step: Math.max((camera.value?.sliceThickness ?? 0) * 0.025, 0.01),
  })

  /** An explanation, with the key that does the same. */
  function withKey(text: string, id: KeybindId) {
    const key = keyText(id)
    return key ? t('VIEWPORT_Camera_Tool_Shortcut', t(text), key) : t(text)
  }
</script>

<div class="panel">
  <p>{t('VIEWPORT_Camera_Tool_Hint')}</p>
  {#if camera.value && settings.value}
    {const now = $derived(camera.value)}
    {const isFlat = $derived(now.mode !== 'Perspective')}

    <Part
      title={t('VIEWPORT_Menubar_View_Mode')}
      tip={withKey('VIEWPORT_Menubar_View_Mode_TT', 'Viewport_Cycle_View_Mode')}
    >
      <Select
        value={now.mode}
        options={modes.map((mode) => ({ value: mode, label: t(`VIEWPORT_ENUM_ViewMode_${mode}`) }))}
        label={t('VIEWPORT_Menubar_View_Mode')}
        onselect={(mode) => camera.change({ kind: 'mode', mode: mode as ViewMode })}
      />
    </Part>

    <Part title={t('VIEWPORT_Menubar_Preset_Views')} tip={t('VIEWPORT_Menubar_Preset_Views_TT')}>
      <div class="buttons">
        {#each views as view (view)}
          <Button
            tip={withKey(`KEY_Viewport_View_${view}_TT`, `Viewport_View_${view}`)}
            onclick={() => camera.change({ kind: 'view', view })}
          >
            {t(`VIEWPORT_ENUM_PresetView_${view}`)}
          </Button>
        {/each}
        <Button
          tip={withKey('VIEWPORT_Menubar_Snap_View_To_Axis_TT', 'Viewport_Snap_View_To_Axis')}
          onclick={() => camera.change({ kind: 'snapToAxis' })}
        >
          {t('VIEWPORT_Menubar_Snap_View_To_Axis')}
        </Button>
      </div>
      <SettingCheck
        {settings}
        name="Viewport_Preset_View_Switch_To_Orthographic"
        text="VIEWPORT_Menubar_Preset_View_Switch_To_Orthographic"
      />
    </Part>

    <Part title={t('VIEWPORT_Menubar_View_Parameters')} tip={t('VIEWPORT_Menubar_View_Parameters_TT')}>
      {#if isFlat}
        <SettingNumber
          {settings}
          name="Viewport_Orthographic_Near_Clip"
          text="VIEWPORT_Menubar_Ortho_Near_Clip"
          range={clip}
        />
        <SettingNumber
          {settings}
          name="Viewport_Orthographic_Far_Clip"
          text="VIEWPORT_Menubar_Ortho_Far_Clip"
          range={clip}
        />
        <CameraNumber
          {camera}
          state={now}
          value="orthographicSize"
          text="VIEWPORT_Menubar_Ortho_Size"
          range={{ min: 0.1, max: 20_000, relative: true }}
        />
        <CameraNumber
          {camera}
          state={now}
          value="panSensitivity"
          text="VIEWPORT_Menubar_Ortho_Pan_Sensitivity"
          range={{ min: 1, max: 100, step: 0.1 }}
        />
        <SettingCheck
          {settings}
          name="Viewport_Orthographic_Zoom_To_Cursor"
          text="VIEWPORT_Menubar_Ortho_Zoom_To_Cursor"
        />
        <SettingCheck {settings} name="Viewport_DisplayScaleBar" text="VIEWPORT_Menubar_Ortho_Scale_Bar" />
      {:else}
        <SettingNumber
          {settings}
          name="Viewport_Perspective_Near_Clip"
          text="VIEWPORT_Menubar_View_Near_Clip"
          range={{ min: 0.01, max: 100, relative: true }}
        />
        <SettingNumber
          {settings}
          name="Viewport_Perspective_Far_Clip"
          text="VIEWPORT_Menubar_View_Far_Clip"
          range={{ min: 0.01, max: 1_000_000, relative: true }}
        />
        <SettingNumber
          {settings}
          name="Viewport_Camera_FOV"
          text="VIEWPORT_Menubar_Camera_FOV"
          range={{ min: 40, max: 140 }}
        />
      {/if}
    </Part>

    {#if !isFlat}
      <Part title={t('VIEWPORT_Menubar_Camera_Movement')} tip={t('VIEWPORT_Menubar_Camera_Movement_TT')}>
        <SettingNumber
          {settings}
          name="Viewport_Camera_Sensitivity"
          text="VIEWPORT_Menubar_Camera_Sensitivity"
          range={{ min: 0, max: 0.1, step: 0.001 }}
        />
        {#each speeds as [value, name] (value)}
          <CameraNumber {camera} state={now} {value} text="VIEWPORT_Menubar_Camera_Speed_{name}" range={speed} />
        {/each}
        {#if now.speedFactor !== 1}
          <p>{t('VIEWPORT_Menubar_Camera_Speed_Factor', String(Number(now.speedFactor.toFixed(3))))}</p>
        {/if}
      </Part>
    {/if}

    {#if now.mode === 'Oblique'}
      <Part title={t('VIEWPORT_ENUM_ViewMode_Oblique')} tip={t('VIEWPORT_Camera_Tool_Oblique_Header_TT')}>
        <CameraNumber
          {camera}
          state={now}
          value="obliqueAngle"
          text="VIEWPORT_Menubar_Oblique_Angle"
          range={{ min: 0, max: 90, step: 0.5 }}
        />
        <CameraNumber
          {camera}
          state={now}
          value="obliqueScaling"
          text="VIEWPORT_Menubar_Oblique_Scaling"
          range={{ min: 0, max: 1, step: 0.01 }}
        />
        <SettingCheck {settings} name="Viewport_Oblique_Snap_To_Axis" text="VIEWPORT_Menubar_Oblique_Snap_To_Axis" />
        <div class="buttons">
          {#each presets as preset (preset)}
            <Button
              tip={t(`VIEWPORT_Menubar_Oblique_${preset}_TT`)}
              onclick={() => camera.change({ kind: 'oblique', preset })}
            >
              {t(`VIEWPORT_Menubar_Oblique_${preset}`)}
            </Button>
          {/each}
        </div>
      </Part>
    {/if}

    {#if isFlat}
      <Part title={t('VIEWPORT_Menubar_Slice')} tip={t('VIEWPORT_Menubar_Slice_TT')}>
        <Checkbox
          checked={now.slice}
          tip={withKey('VIEWPORT_Menubar_Slice_Enabled_TT', 'Viewport_Toggle_Slice')}
          onchange={(on) => camera.change({ kind: 'slice', on })}
        >
          {t('VIEWPORT_Menubar_Slice_Enabled')}
        </Checkbox>
        <CameraNumber
          {camera}
          state={now}
          value="sliceThickness"
          text="VIEWPORT_Menubar_Slice_Thickness"
          range={{ min: 0.1, max: 10_000, relative: true }}
          disabled={!now.slice}
        />
        <CameraNumber
          {camera}
          state={now}
          value="sliceDistance"
          text="VIEWPORT_Menubar_Slice_Distance"
          range={distance}
          disabled={!now.slice}
        />
      </Part>
    {/if}

    <Part title={t('VIEWPORT_Menubar_Camera_Clip')} tip={t('VIEWPORT_Menubar_Camera_Clip_TT')}>
      {#if isFlat}
        <p>{t('VIEWPORT_Menubar_Camera_Clip_Perspective_Only')}</p>
      {:else}
        <SettingCheck {settings} name="Viewport_Camera_Clip_Enabled" text="VIEWPORT_Menubar_Camera_Clip_Enabled" />
        <SettingNumber
          {settings}
          name="Viewport_Camera_Clip_Radius"
          text="VIEWPORT_Menubar_Camera_Clip_Radius"
          range={{ min: 0.1, max: 1000, relative: true }}
        />
      {/if}
    </Part>

    <Part title={t('VIEWPORT_Camera_Tool_Reset_Header')} tip={t('VIEWPORT_Camera_Tool_Reset_Header_TT')}>
      <div class="buttons">
        <Button
          tip={t('VIEWPORT_Menubar_Action_Reset_Camera_Settings_TT')}
          onclick={() => camera.change({ kind: 'reset' })}
        >
          {t('VIEWPORT_Menubar_Action_Reset_Camera_Settings')}
        </Button>
      </div>
    </Part>
  {/if}
</div>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  p {
    margin: 0;
    color: var(--kit-muted);
  }
</style>
