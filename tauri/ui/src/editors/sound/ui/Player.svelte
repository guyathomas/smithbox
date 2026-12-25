<!-- Play, pause, stop and seek, how far an export is, and the replaced sounds that aren't saved (`SoundPlayerBar.cs`). The
     project has one player for all views. -->
<script lang="ts">
  import { platform, resource } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, latest, Progress, t, tooltip } from '$lib/kit'
  import { saveCurrent } from '$lib/shell'
  import type { PlayerInfo, SoundOverview } from '../../../bindings/ed-sound/backend'
  import { docOutdated, formatTime, run, useSound } from './shared.svelte'

  const sound = useSound()
  const { api, state: shared } = sound
  const { exporting, finding } = shared
  const panel = $derived(sound.panel)

  const overview = resource(() => api.call('sound/overview'), {
    outdated: (event, value) =>
      event.kind === 'locale-changed' || docOutdated(event, api.id, value && [value.list, value.edits, value.player]),
  })
  const answer = resource(() => api.call('sound/player').then((info) => ({ info, at: performance.now() })), {
    outdated: (event) => docOutdated(event, api.id, overview.value && [overview.value.player]),
  })
  const player = $derived(answer.value?.info)

  /** Between two events of the player the position goes on by the clock. */
  let now = $state(performance.now())
  const isPlaying = $derived(player?.state === 'Playing')
  $effect(() => {
    if (!isPlaying) return
    const timer = setInterval(() => (now = performance.now()), 100)
    return () => clearInterval(timer)
  })
  const heard = $derived.by(() => {
    if (!answer.value) return 0
    const { info, at } = answer.value
    const { position, duration, isLooping } = info
    if (info.state !== 'Playing') return position
    const passed = position + Math.max(0, now - at) / 1000
    if (!duration || passed < duration) return passed
    return isLooping ? passed % duration : duration
  })
  /** Where the grips are, until the player has said that it is there. */
  let dragged = $state<number>()
  let volume = $state<number>()
  let isHeld = false
  $effect(() => {
    if (answer.value && !isHeld) dragged = volume = undefined
  })
  const position = $derived(dragged ?? heard)

  const isActive = (info: PlayerInfo) => info.state === 'Playing' || info.state === 'Paused' || info.state === 'Loading'
  /** Play starts the selected sound if the player has another one. */
  const starts = $derived(
    panel?.toPlay != null && !(player && isActive(player) && player.sound === panel.toPlay) ? panel.toPlay : undefined,
  )
  const pauses = $derived(isPlaying && starts === undefined)
  const states = {
    Stopped: 'SOUND_Player_State_Stopped',
    Loading: 'SOUND_Player_State_Loading',
    Playing: 'SOUND_Player_State_Playing',
    Paused: 'SOUND_Player_State_Paused',
    Failed: 'SOUND_Player_State_Failed',
  } as const

  function seek(to: number, isDone: boolean) {
    dragged = to
    isHeld = !isDone
    if (isDone) run(api.call('sound/seek', to))
  }
  const setVolume = latest((to: number) => api.call('sound/set-volume', to).catch(() => {}))
  function turn(percent: number, isDone: boolean) {
    volume = percent
    isHeld = !isDone
    setVolume.call(percent / 100)
  }
  const percent = $derived(volume ?? Math.round((player?.volume ?? 1) * 100))

  // What a save writes is only known once every bank was looked through
  const edits = $derived(overview.value?.canEdit ? overview.value.editCount : 0)
  const files = $derived(overview.value?.filesToSave)
  const mustFind = $derived(edits > 0 && files === null)
  /** Once for each answer: the next one comes when Rust has told that they are found. */
  let lookedFor: SoundOverview | undefined
  $effect(() => {
    if (mustFind && !finding.running && !finding.error && overview.value !== lookedFor) {
      lookedFor = overview.value
      void finding.run((options) => api.startTask('sound/find-edited-banks', null, options))
    }
  })
  function lookAgain() {
    lookedFor = undefined
    finding.error = undefined
  }
  const someFiles = $derived((files?.slice(0, 40).join('\n') ?? '') + ((files?.length ?? 0) > 40 ? '\n…' : ''))

  const exported = $derived(shared.exported)
  const result = $derived.by(() => {
    if (!exported || exporting.running) return
    const { label, report, cancelled } = exported
    if (cancelled) return t('SOUND_Export_Cancelled', label)
    if (!report) return
    const { done, total, failed } = report
    const key = failed || !total ? 'SOUND_Export_Result_Failed' : 'SOUND_Export_Result_Done'
    return t(key, label, done, total, failed)
  })
  function dismiss() {
    shared.exported = undefined
    exporting.error = undefined
  }
</script>

{#if answer.error && !player}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if player}
  <div class="player">
    <div class="title" role="status">
      <span class="muted">{t(states[player.state])}</span>
      <span class="kit-cut">{player.name ?? t('SOUND_Player_Nothing')}</span>
    </div>
    <div class="line">
      <Button
        icon={pauses ? 'Pause' : 'Play'}
        tip={t('SOUND_Player_Play_TT')}
        disabled={starts === undefined && !isActive(player)}
        onclick={() => (starts === undefined ? run(api.call('sound/pause')) : sound.play(starts))}
      >
        {t(pauses ? 'SOUND_Player_Pause' : 'SOUND_Player_Play')}
      </Button>
      <Button
        icon="Stop"
        tip={t('SOUND_Player_Stop_TT')}
        disabled={!isActive(player)}
        onclick={() => run(api.call('sound/stop'))}
      >
        {t('SOUND_Player_Stop')}
      </Button>
      <Checkbox
        checked={player.isLooping}
        tip={t('SOUND_Player_Loop_TT')}
        onchange={(on) => api.call('sound/set-loop', on)}
      >
        {t('SOUND_Player_Loop')}
      </Checkbox>
      <label class="line" {@attach tooltip(t('SOUND_Player_Volume_TT'))}>
        {t('SOUND_Player_Volume')}
        <input
          type="range"
          min="0"
          max="100"
          value={percent}
          oninput={(event) => turn(event.currentTarget.valueAsNumber, false)}
          onchange={(event) => turn(event.currentTarget.valueAsNumber, true)}
        />
        <span class="percent">{percent}%</span>
      </label>
    </div>
    <div class="line" {@attach tooltip(t('SOUND_Player_Position_TT'))}>
      <input
        class="position"
        type="range"
        min="0"
        max={player.duration || 1}
        step="any"
        value={position}
        disabled={!player.duration}
        aria-label={t('SOUND_Player_Position')}
        aria-valuetext={formatTime(position)}
        oninput={(event) => seek(event.currentTarget.valueAsNumber, false)}
        onchange={(event) => seek(event.currentTarget.valueAsNumber, true)}
      />
      <span class="time">{formatTime(position)} / {player.duration ? formatTime(player.duration) : '-'}</span>
    </div>
    {#if player.state === 'Failed' && player.error}<ErrorPanel error={player.error} compact />{/if}

    {#if exporting.running && exported}
      <Progress
        value={exporting.info?.progress ?? null}
        label={t('SOUND_Export_Preparing', exported.label)}
        message={exporting.info?.message}
        oncancel={() => exporting.cancel()}
      />
    {:else if result || exporting.error}
      <div class="line">
        {#if result}<span role="status">{result}</span>{/if}
        {#if exported?.report}
          {const { folder } = $derived(exported.report)}
          <Button tip={folder} onclick={() => run(platform.openFolder(folder))}>{t('SOUND_Export_Open_Folder')}</Button>
        {/if}
        <Button onclick={dismiss}>{t('SOUND_Export_Dismiss')}</Button>
      </div>
      {#if exported?.report?.firstError}<p class="problem">{exported.report.firstError}</p>{/if}
      {#if exporting.error}<ErrorPanel error={exporting.error} compact />{/if}
    {/if}

    {#if edits}
      {#if finding.running}
        <Progress
          value={finding.info?.progress ?? null}
          label={t('SOUND_Edits_Finding')}
          message={finding.info?.message}
        />
      {:else}
        {#if finding.error}
          <ErrorPanel error={finding.error} compact onretry={lookAgain} />
        {/if}
        <div class="line">
          <span role="status" {@attach tooltip({ text: someFiles, wide: true })}>
            {t('SOUND_Edits_Pending', edits, files?.length ?? '?')}
          </span>
          <Button tip={t('SOUND_Menubar_Save_TT')} onclick={() => run(saveCurrent())}>
            {t('EDITOR_Menubar_Action_Save')}
          </Button>
        </div>
      {/if}
    {/if}
    {#if overview.value?.decoderError}<ErrorPanel error={overview.value.decoderError} compact />{/if}
  </div>
{/if}

<style>
  .player {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    height: 100%;
    padding: 0.6rem;
    overflow-y: auto;
  }

  .title {
    display: flex;
    gap: 0.4rem;
    min-width: 0;
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem 0.7rem;
  }

  .muted {
    color: var(--kit-muted);
  }

  .percent {
    min-width: 3rem;
  }

  .position {
    flex: 1;
    min-width: 6rem;
  }

  .time {
    font-variant-numeric: tabular-nums;
  }

  .problem {
    margin: 0;
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
