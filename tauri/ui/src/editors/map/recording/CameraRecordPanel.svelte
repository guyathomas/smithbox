<script lang="ts">
  import { ApiError, useProject } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, TextField, t, tooltip } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import { liveCamera } from '$lib/viewport/panels/commands.svelte'
  import Part from '$lib/viewport/panels/Part.svelte'
  import SettingCheck from '$lib/viewport/panels/SettingCheck.svelte'
  import SettingNumber from '$lib/viewport/panels/SettingNumber.svelte'
  import type { ClipFile, ClipInfo } from '../../../bindings/ed-preview/clips'
  import type { Recorder } from './recorder.svelte'

  let { recorder }: { recorder: Recorder } = $props()
  const api = useProject()
  const settings = liveSettings()
  const camera = liveCamera(() => recorder.viewport)
  const status = $derived(recorder.status)
  const recording = $derived(status.mode === 'Recording')
  const playing = $derived(status.mode === 'Playing')
  const frozen = $derived(recording || recorder.busy)
  let clips = $state.raw<ClipInfo[]>([])
  let error = $state.raw<ApiError>()
  let busy = $state(false)
  let confirm = $state.raw<ClipFile>()
  let request = 0

  async function refresh() {
    const id = ++request
    try {
      const list = await api.startTask('preview/clips/list', null).done
      if (request === id) {
        clips = list
        error = undefined
        confirm = undefined
      }
    } catch (reason) {
      if (request === id) error = ApiError.from(reason)
    }
  }
  $effect(() => {
    void recorder.revision
    void refresh()
  })

  async function rename(name: string, file: ClipFile) {
    busy = true
    try {
      const updated = await api.startTask('preview/clips/rename', { file, name }).done
      recorder.renamed(file, updated)
      await refresh()
    } finally {
      busy = false
    }
  }

  async function remove(file: ClipFile) {
    if (confirm !== file) {
      confirm = file
      return
    }
    busy = true
    try {
      if (recorder.isPlaying(file)) {
        await recorder.stop()
        if (recorder.error || recorder.isPlaying(file)) return
      }
      await api.startTask('preview/clips/remove', file).done
      await refresh()
    } catch (reason) {
      error = ApiError.from(reason)
    } finally {
      confirm = undefined
      busy = false
    }
  }

  function describe(clip: ClipInfo) {
    return t('MAP_CameraRecord_Clip_TT', clip.mapId, clip.created, clip.captureRate, clip.samples, clip.smoothedSeconds)
  }
</script>

<div class="recording">
  <p>{t('MAP_CameraRecord_Description')}</p>
  <Part title={t('MAP_CameraRecord_Record_Header')} tip={t('MAP_CameraRecord_Record_Header_TT')}>
    <div class="controls">
      <Checkbox
        checked={recorder.armed}
        disabled={recorder.busy}
        onchange={(on) => recorder.setArmed(on)}
        tip={t('MAP_CameraRecord_Record_Mode_TT', recorder.key)}
      >
        {t('MAP_CameraRecord_Record_Mode')}
      </Checkbox>
      {#if status.mode === 'Unsaved'}
        <Button disabled={recorder.busy} onclick={() => recorder.stop()}>{t('MAP_CameraRecord_Retry')}</Button>
      {:else if recorder.armed}
        <Button disabled={recorder.busy} onclick={() => recorder.toggle()}>
          {t(recording ? 'MAP_CameraRecord_Stop' : 'MAP_CameraRecord_Record_Header')}
        </Button>
      {/if}
      {#if playing}
        <Button disabled={recorder.busy} onclick={() => recorder.stop()}>{t('MAP_CameraRecord_Stop_Playback')}</Button>
      {/if}
    </div>
    {#if recording}
      <p role="status">{t('MAP_CameraRecord_Status_Recording_Time', status.seconds.toFixed(1), status.samples)}</p>
      {#if camera.value && camera.value.mode !== 'Perspective'}
        <p>{t('MAP_CameraRecord_Status_Not_Perspective')}</p>
      {/if}
    {:else if playing}
      <p role="status">{t('MAP_CameraRecord_Playing', recorder.playingName, status.seconds.toFixed(1))}</p>
    {/if}
    {#if recorder.message}<p role="status">{recorder.message}</p>{/if}
    {#if recorder.error}<ErrorPanel compact error={recorder.error} />{/if}
  </Part>
  <Part title={t('MAP_CameraRecord_Settings_Header')} tip={t('MAP_CameraRecord_Settings_Header_TT')}>
    <SettingNumber
      {settings}
      disabled={frozen}
      name="MapEditor_CameraRecord_Capture_Rate"
      text="MAP_CameraRecord_Capture_Rate"
      range={{ min: 1, max: 240, step: 1 }}
      late
    />
    <SettingCheck
      {settings}
      disabled={frozen}
      name="MapEditor_CameraRecord_Auto_Smooth"
      text="MAP_CameraRecord_Auto_Smooth"
    />
    {#if settings.value?.MapEditor_CameraRecord_Auto_Smooth}
      <SettingNumber
        {settings}
        disabled={frozen}
        name="MapEditor_CameraRecord_Smooth_Seconds"
        text="MAP_CameraRecord_Smooth_Seconds"
        range={{ min: 0.01, max: 10, step: 0.01 }}
        late
      />
    {/if}
  </Part>
  <Part title={t('MAP_CameraRecord_Clips_Header')}>
    <div class="controls">
      <Button disabled={busy} tip={t('MAP_CameraRecord_Refresh_TT')} onclick={refresh}>
        {t('MAP_CameraRecord_Refresh')}
      </Button>
    </div>
    {#if error}
      <ErrorPanel compact {error} onretry={refresh} />
    {/if}
    {#each clips as clip (clip.file.key)}
      <div class="clip" {@attach tooltip(describe(clip))}>
        <TextField
          value={clip.name}
          target={clip.file}
          label={t('MAP_CameraRecord_Rename')}
          disabled={busy || recorder.busy}
          oncommit={rename}
        />
        <span>{clip.duration.toFixed(2)} s</span>
        <Button
          disabled={busy || recorder.busy || recorder.hasTake}
          tip={t('MAP_CameraRecord_Play_TT')}
          onclick={() => recorder.play(clip)}
        >
          {t(recorder.isPlaying(clip.file) ? 'MAP_CameraRecord_Stop' : 'MAP_CameraRecord_Play')}
        </Button>
        <Button
          disabled={busy || recorder.busy}
          tip={t('MAP_CameraRecord_Delete_TT')}
          onclick={() => remove(clip.file)}
        >
          {t(confirm === clip.file ? 'MAP_CameraRecord_Delete_Confirm' : 'MAP_CameraRecord_Delete')}
        </Button>
      </div>
    {:else}
      {#if !error}<p>{t('MAP_CameraRecord_No_Clips')}</p>{/if}
    {/each}
  </Part>
</div>

<style>
  .recording {
    display: flex;
    flex-direction: column;
    padding: 0.5rem;
    gap: 0.8rem;
    overflow: auto;
  }
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .controls {
    display: flex;
    gap: 0.5rem;
    flex-wrap: wrap;
    align-items: center;
  }
  .clip {
    display: grid;
    align-items: center;
    grid-template-columns: minmax(5rem, 1fr) max-content max-content max-content;
    gap: 0.4rem;
    font-variant-numeric: tabular-nums;
  }
</style>
