<!-- Makes a clip that was recorded in the Map Editor the motion of the camera (`DisplayRecordedClips` of
     `CutscenePropertiesView.cs`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import type { ProjectApi } from '$lib/api'
  import { Button, Checkbox, RangeField, Section, Select, t, tooltip } from '$lib/kit'
  import { Job } from '$lib/shell'
  import type { RecordedCameraClip } from '../../../bindings/ed-cutscene/ui'

  interface Props {
    api: ProjectApi
    view: number
    camera: number
    /** The last frame of the camera. */
    last: number
    playhead: number
    framerate: number
    map: string | null
  }
  let { api, view, camera, last, playhead, framerate, map }: Props = $props()

  let clips = $state.raw<RecordedCameraClip[]>()
  const reading = new Job<RecordedCameraClip[]>()
  const applying = new Job<string>()
  async function refresh() {
    await reading.run((options) => {
      const task = api.startTask('cutscene/camera/clips', undefined, options)
      void task.done.then((found) => (clips = found)).catch(() => {})
      return task
    })
  }
  $effect(() => untrack(() => void refresh()))

  let file = $state('')
  let start = $state(0)
  let keyStep = $state(0)
  let fit = $state(false)
  let done = $state('')
  const clip = $derived(clips?.find((clip) => clip.file === file))

  const labelOf = ({ name, duration, map }: RecordedCameraClip) =>
    map
      ? t('CUTSCENE_Clip_Label_Map', name, duration.toFixed(1), map)
      : t('CUTSCENE_Clip_Label', name, duration.toFixed(1))
  const frames = $derived((clip?.duration ?? 0) * framerate)
  const from = $derived(Math.min(start, last))
  const room = $derived(last - from)

  async function apply() {
    done = ''
    if (!clip) return
    const args = { view, camera, file: clip.file, startFrame: from, fit, keyStep }
    await applying.run((options) => {
      const task = api.startTask('cutscene/camera/clips/apply', args, options)
      void task.done.then((text) => (done = text)).catch(() => {})
      return task
    })
  }
</script>

{#snippet refreshButton()}
  <Button tip={t('CUTSCENE_Clip_Refresh_TT')} disabled={reading.running} onclick={() => void refresh()}>
    {t('CUTSCENE_Clip_Refresh')}
  </Button>
{/snippet}

<Section title={t('CUTSCENE_Clip_Header')}>
  {#if reading.error}<p class="warning" role="alert">{reading.error.message}</p>{/if}
  {#if clips && !clips.length}
    <p>{t('CUTSCENE_Clip_None')}</p>
    <div>{@render refreshButton()}</div>
  {:else if clips}
    <div class="fields">
      <span>{t('CUTSCENE_Clip_Clip')}</span>
      <div class="line">
        <div class="clip">
          <Select
            value={file}
            options={clips.map((clip) => ({ value: clip.file, label: labelOf(clip) }))}
            text={clip ? undefined : t('CUTSCENE_Clip_Choose')}
            label={t('CUTSCENE_Clip_Clip')}
            tip={t('CUTSCENE_Clip_Clip_TT')}
            onselect={(chosen) => {
              file = chosen
              done = ''
            }}
          />
        </div>
        {@render refreshButton()}
      </div>
      <span>{t('CUTSCENE_Clip_Start')}</span>
      <div class="line" {@attach tooltip(t('CUTSCENE_Clip_Start_TT'))}>
        <RangeField
          value={from}
          range={{ min: 0, max: last, step: 1, perUnit: 1 }}
          label={t('CUTSCENE_Clip_Start')}
          onchange={(value) => void (start = value)}
          bare
        />
        <Button
          tip={t('CUTSCENE_Clip_Start_Playhead_TT')}
          onclick={() => (start = Math.min(Math.max(playhead, 0), last))}
        >
          {t('CUTSCENE_Clip_Start_Playhead')}
        </Button>
      </div>
      <span>{t('CUTSCENE_Clip_Key_Step')}</span>
      <div {@attach tooltip(t('CUTSCENE_Clip_Key_Step_TT'))}>
        <RangeField
          value={keyStep}
          range={{ min: 0, max: 300, step: 1, perUnit: 1 }}
          label={t('CUTSCENE_Clip_Key_Step')}
          onchange={(value) => void (keyStep = value)}
          bare
        />
      </div>
    </div>
    <Checkbox checked={fit} onchange={(on) => void (fit = on)} tip={t('CUTSCENE_Clip_Fit_TT')}>
      {t('CUTSCENE_Clip_Fit')}
    </Checkbox>
    {#if clip}
      {#if !fit && frames > room + 0.5}
        <p class="warning">{t('CUTSCENE_Clip_Too_Long', frames.toFixed(0), room)}</p>
      {:else if !fit && frames < room - 0.5}
        <p>{t('CUTSCENE_Clip_Too_Short', frames.toFixed(0), room)}</p>
      {/if}
      {#if clip.map && map && clip.map.toLowerCase() !== map.toLowerCase()}
        <p class="warning">{t('CUTSCENE_Clip_Other_Map', clip.map, map)}</p>
      {/if}
    {/if}
    <div>
      <Button tip={t('CUTSCENE_Clip_Apply_TT')} disabled={!clip || applying.running} onclick={() => void apply()}>
        {t('CUTSCENE_Clip_Apply')}
      </Button>
    </div>
    {#if applying.error}<p class="warning" role="alert">{applying.error.message}</p>{/if}
    {#if done}<p role="status">{done}</p>{/if}
  {/if}
</Section>

<style>
  .fields {
    display: grid;
    grid-template-columns: 8rem minmax(0, 1fr);
    align-items: center;
    gap: 0.3rem;
  }

  .line {
    display: flex;
    align-items: center;
    gap: 0.3rem;
  }

  .clip {
    flex: 1;
    min-width: 0;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
