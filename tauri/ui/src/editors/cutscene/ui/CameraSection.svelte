<!-- The motion of the camera whose event is selected: that of the game, or keys (`DisplayCameraClip` of
     `CutscenePropertiesView.cs`). Nothing for other events. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, RangeField, Section, Select, t, Table, tooltip } from '$lib/kit'
  import { PropertyGrid } from '$lib/props'
  import type { CameraClipFormat, CameraKeyCurve, CameraKeysMode, ShownCut } from '../../../bindings/ed-cutscene/ui'
  import { settingsOf } from '$lib/shell'
  import { useScene } from '../viewport/live.svelte'
  import Gizmo from '../viewport/Gizmo.svelte'
  import RecordedClip from './RecordedClip.svelte'
  import { run, short, vector, type Cutscenes } from './shared.svelte'

  interface Props {
    cutscenes: Cutscenes
    cut: ShownCut
    isUnsaved: boolean
    /** The one behind the cutscene. */
    map: string | null
  }
  let { cutscenes, cut, isUnsaved, map }: Props = $props()

  // svelte-ignore state_referenced_locally
  const { api, view, clock, outdated, ofView } = cutscenes
  const answer = resource(() => api.call('cutscene/camera', ofView()), { outdated })
  const camera = $derived(answer.value ?? undefined)
  const graph = resource(() => api.call('cutscene/timeline', ofView()), { outdated })
  const fov = $derived(
    graph.value?.cameras.find((one) => one.camera === camera?.camera)?.fovs[Math.floor(clock.at)] ?? null,
  )
  const playhead = $derived(Math.round(clock.at))
  const last = $derived(Math.max((camera?.clip?.frames ?? cut.frames) - 1, 0))
  const key = $derived(camera?.keys.find(({ frame }) => frame === camera.key))
  const live = useScene()
  const options = settingsOf(['CutsceneEditor_Look_Through_Camera'])
  const through = $derived(options.values.CutsceneEditor_Look_Through_Camera ?? false)
  const fromView = (camera: number) => {
    if (!through && live.active?.picture.cut === cut.id)
      run(live.active.choose({ kind: 'Key', camera, frame: playhead }))
  }
  let every = $state(15)

  const modes: CameraKeysMode[] = ['Vanilla', 'Offset', 'Keyed']
  const formats: CameraClipFormat[] = ['Auto', 'Spline', 'Interleaved']
  const curves: CameraKeyCurve[] = ['Smooth', 'Linear', 'Hold']
  const choices = (values: readonly string[], text: string) =>
    values.map((value) => ({ value, label: t(`${text}_${value}`) }))
  const ofCamera = (camera: number) => ({ ...ofView(), camera })

  const columns = [
    { id: 'frame', label: t('CUTSCENE_Keys_Frame'), share: 0.4 },
    { id: 'values', label: t('CUTSCENE_Keys_Values'), share: 3 },
    { id: 'curve', label: t('CUTSCENE_Keys_Interpolation'), share: 0.6 },
  ]
  function select(frame: number) {
    clock.seek(frame)
    run(api.call('cutscene/view/select-key', { ...ofView(), frame }))
  }
</script>

{#if camera}
  <div class="camera">
    <Section title={t('CUTSCENE_Camera_Clip')}>
      {#if !camera.clip}
        <p class="muted">{t('CUTSCENE_Properties_None')}</p>
      {:else}
        {const { camera: id, mode, format } = $derived(camera)}
        {const clip = $derived(camera.clip)}
        <p>
          {t(
            'CUTSCENE_Camera_Clip_Summary',
            t(`CUTSCENE_Camera_Format_${clip.isSpline ? 'Spline' : 'Interleaved'}`),
            clip.frames,
            fov === null ? '-' : short(fov, 2),
          )}
        </p>
        <div class="fields">
          <span>{t('CUTSCENE_Keys_Mode')}</span>
          <Select
            value={mode}
            target={id}
            options={choices(modes, 'CUTSCENE_Keys_Mode')}
            label={t('CUTSCENE_Keys_Mode')}
            tip={t('CUTSCENE_Keys_Mode_TT')}
            onselect={(mode, camera) =>
              api.call('cutscene/camera/mode', { ...ofCamera(camera), mode: mode as CameraKeysMode })}
          />
          {#if mode === 'Offset' && camera.lacksVanilla}
            <p class="warning wide">{t('CUTSCENE_Keys_No_Vanilla')}</p>
          {/if}
          <span>{t('CUTSCENE_Camera_Format')}</span>
          <Select
            value={format}
            target={id}
            options={choices(formats, 'CUTSCENE_Camera_Format')}
            label={t('CUTSCENE_Camera_Format')}
            tip={t('CUTSCENE_Camera_Format_TT')}
            onselect={(format, camera) =>
              api.call('cutscene/camera/format', { ...ofCamera(camera), format: format as CameraClipFormat })}
          />
          <RangeField
            value={every}
            range={{ min: 1, max: 1000, step: 1, perUnit: 1 }}
            label={t('CUTSCENE_Keys_Convert')}
            onchange={(value) => void (every = value)}
            bare
          />
          <div class="convert">
            <Button
              tip={t('CUTSCENE_Keys_Convert_TT')}
              onclick={() => run(api.call('cutscene/camera/convert', { ...ofCamera(id), every }))}
            >
              {t('CUTSCENE_Keys_Convert')}
            </Button>
          </div>
        </div>
      {/if}
    </Section>
    {#if camera.clip}
      {const { camera: id, mode, keys } = $derived(camera)}
      <RecordedClip {api} view={view.view} camera={id} {last} {playhead} framerate={cut.framerate} {map} />
      {#if mode === 'Vanilla'}
        <p>{t('CUTSCENE_Keys_Vanilla_Hint')}</p>
      {:else}
        <div class="buttons">
          <Button
            icon="Plus"
            tip={t('CUTSCENE_Keys_Add_TT')}
            onclick={() => run(api.call('cutscene/camera/keys/add', { ...ofCamera(id), frame: playhead }))}
          >
            {t('CUTSCENE_Keys_Add')}
          </Button>
          <Button
            icon="Camera"
            tip={t('CUTSCENE_Keys_From_View_TT')}
            disabled={through ? t('CUTSCENE_Keys_From_View_Disabled_TT') : live.active?.picture.cut !== cut.id}
            onclick={() => fromView(id)}
          >
            {t('CUTSCENE_Keys_From_View')}
          </Button>
          <Button
            icon="Times"
            disabled={!key}
            onclick={() => key && run(api.call('cutscene/camera/keys/delete', { ...ofCamera(id), frame: key.frame }))}
          >
            {t('CUTSCENE_Keys_Delete')}
          </Button>
          <span class="muted">{t('CUTSCENE_Keys_Count', keys.length)}</span>
        </div>
        {#if key}<Gizmo />{/if}
        {#if keys.length}
          <div class="table">
            <Table {columns} label={t('CUTSCENE_Keys_Count', keys.length)} count={keys.length}>
              {#each keys as { frame, position, rotation, fov, curve } (frame)}
                <!-- The button in it is for the keyboard -->
                <!-- svelte-ignore a11y_click_events_have_key_events -->
                <!-- svelte-ignore a11y_interactive_supports_focus -->
                <div
                  class={['kit-table-row', 'key', { selected: frame === camera.key }]}
                  role="row"
                  aria-selected={frame === camera.key}
                  onclick={() => select(frame)}
                >
                  <div role="cell"><button type="button">{frame}</button></div>
                  <div role="cell">{vector(position)} {vector(rotation)}° {short(fov, 2)}°</div>
                  <div role="cell">{t(`CUTSCENE_Keys_Interpolation_${curve}`)}</div>
                </div>
              {/each}
            </Table>
          </div>
        {/if}
        {#if key}
          {const { frame, curve } = $derived(key)}
          <Section title={t(mode === 'Offset' ? 'CUTSCENE_Keys_Key_Offset' : 'CUTSCENE_Keys_Key', frame)}>
            <div class="fields">
              <span>{t('CUTSCENE_Keys_Frame')}</span>
              <RangeField
                value={frame}
                range={{ min: 0, max: last, step: 1, perUnit: 1 }}
                label={t('CUTSCENE_Keys_Frame')}
                onchange={(to) => run(api.call('cutscene/camera/keys/move', { ...ofCamera(id), frame, to }))}
                bare
              />
              <span>{t('CUTSCENE_Keys_Interpolation')}</span>
              <Select
                value={curve}
                target={{ camera: id, frame }}
                options={choices(curves, 'CUTSCENE_Keys_Interpolation')}
                label={t('CUTSCENE_Keys_Interpolation')}
                tip={t('CUTSCENE_Keys_Interpolation_TT')}
                onselect={(curve, key) =>
                  api.call('cutscene/camera/keys/curve', { ...ofView(), ...key, curve: curve as CameraKeyCurve })}
              />
            </div>
            <div class="grid">
              <PropertyGrid
                target={{ source: 'cutscene/camera-key', objects: [id], view: view.view }}
                history={view.history}
                label={t('CUTSCENE_Keys_Key', frame)}
              />
            </div>
            {#if isUnsaved}<p class="unsaved">{t('CUTSCENE_Properties_Unsaved')}</p>{/if}
          </Section>
        {/if}
      {/if}
    {/if}
  </div>
{/if}

<style>
  .camera {
    display: flex;
    flex: 1 1 50%;
    flex-direction: column;
    gap: 0.5rem;
    min-height: 6rem;
    padding: 0.3rem;
    border-top: 1px solid var(--kit-line);
    overflow: auto;
  }

  .fields {
    display: grid;
    grid-template-columns: 8rem minmax(0, 1fr);
    align-items: center;
    gap: 0.3rem;
  }

  .convert :global(button) {
    max-width: 100%;
    min-height: var(--kit-control);
    height: auto;
  }

  .convert :global(.kit-cut) {
    padding-block: 0.16rem;
    white-space: normal;
    overflow-wrap: anywhere;
  }

  .wide {
    grid-column: 1 / -1;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }

  .table {
    flex: none;
    max-height: 13rem;
    overflow: auto;
  }

  .key {
    cursor: pointer;
  }

  .key button {
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
  }

  .selected {
    background: var(--ImGui_Selection);
  }

  .grid {
    flex: none;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .muted {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .unsaved {
    color: var(--ImGui_Benefit_Text_Color);
  }
</style>
