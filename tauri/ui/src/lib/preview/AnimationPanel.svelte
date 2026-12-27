<!-- Plays the animations of what is selected in a viewport. A section of an editor's tools. C#: AnimationPreviewPanel. -->
<script lang="ts">
  import { callApp, resource } from '$lib/api'
  import { Button, Checkbox, latest, RangeField, t, tooltip } from '$lib/kit'
  import type { AnimationAction, AnimationRow } from '../../bindings/ed-preview/animations'
  import type { ViewportId } from '../../bindings/sb-render/presenter'
  import { changes } from '../viewport/panels/commands.svelte'
  import Part from '../viewport/panels/Part.svelte'
  import Cells from './Cells.svelte'

  interface Props {
    viewport: ViewportId
  }

  const { viewport }: Props = $props()

  /** How often the time is read while something plays, in ms. */
  const PAUSE = 100

  let filter = $state('')

  const answer = resource(() => callApp('viewport/animation', viewport), {
    outdated: changes(() => viewport, 'Animation'),
  })
  const panel = $derived(answer.value)
  const playback = $derived(panel?.playback)
  const isReady = $derived(panel?.state === 'Ready')

  /** All that changes the list. It is long, so it isn't asked for whenever the time moves. */
  const about = $derived(panel && [viewport, panel.model, panel.state, panel.starting, playback?.animation].join('|'))
  let tries = $state(0)
  const list = resource(
    async () => {
      const of = about
      void tries
      return { of, rows: isReady ? await callApp('viewport/animation/list', viewport) : [] }
    },
    { outdated: () => false },
  )
  interface Entry extends AnimationRow {
    number: number
  }
  const entries = $derived((isReady ? (list.value?.rows ?? []) : []).map((row, number): Entry => ({ ...row, number })))
  const shown = $derived.by(() => {
    const wanted = filter.toLowerCase()
    return wanted ? entries.filter(({ name }) => name.toLowerCase().includes(wanted)) : entries
  })

  $effect(() => {
    if (!playback?.isPlaying) return
    const timer = setInterval(() => {
      if (!answer.loading && !document.hidden) answer.refresh()
    }, PAUSE)
    return () => clearInterval(timer)
  })

  async function act(action: AnimationAction) {
    await callApp('viewport/animation/act', { viewport, action })
    answer.refresh()
  }

  async function play(entry: Entry) {
    await act({ kind: 'Play', value: entry.number })
    tries++
  }

  /** Where it is dragged to, until the program is there. */
  let wanted = $state<number>()
  const seek = latest(async (value: number) => {
    await callApp('viewport/animation/act', { viewport, action: { kind: 'Seek', value } })
  })
  function drag(value: number, isDone: boolean) {
    wanted = isDone ? undefined : value
    seek.call(value)
  }
  const time = $derived(wanted ?? playback?.time ?? 0)
  const timeText = $derived(
    playback && t('PREVIEW_Animation_Time_Text', time.toFixed(2), playback.duration.toFixed(2), playback.frame),
  )

  const messages = {
    Nothing: 'PREVIEW_Animation_Hint',
    Loading: 'PREVIEW_Animation_Loading',
    Failed: 'PREVIEW_Animation_Failed',
    Empty: 'PREVIEW_Animation_None',
  } as const
</script>

{#if panel}
  <div class="panel">
    {#if panel.starting}<p>{t('PREVIEW_Animation_Starting', panel.starting)}</p>{/if}
    {#if panel.playing + panel.held}
      <div class="line">
        <span>
          {panel.playing === 1
            ? t('PREVIEW_Animation_Playing_One', panel.held)
            : t('PREVIEW_Animation_Playing', panel.playing, panel.held)}
        </span>
        <Button tip={t('PREVIEW_Animation_Stop_All_TT')} onclick={() => act({ kind: 'StopAll' })}>
          {t('PREVIEW_Animation_Stop_All')}
        </Button>
      </div>
    {/if}
    {#if panel.model}
      <strong {@attach tooltip(t('PREVIEW_Animation_Model_TT'))}>{t('PREVIEW_Animation_Model', panel.model)}</strong>
    {/if}
    {#if panel.state !== 'Ready'}
      <p role="status">{t(messages[panel.state])}</p>
    {:else}
      {#if playback}
        <Part title={t('PREVIEW_Animation_Playback')}>
          <input
            type="range"
            min="0"
            max={playback.duration || 1}
            step="any"
            value={time}
            aria-label={t('PREVIEW_Animation_Time')}
            aria-valuetext={timeText}
            oninput={(event) => drag(event.currentTarget.valueAsNumber, false)}
            onchange={(event) => drag(event.currentTarget.valueAsNumber, true)}
          />
          <span class="time">{timeText}</span>
          <div class="line">
            <Button onclick={() => act({ kind: 'SetPlaying', value: !playback.isPlaying })}>
              {t(playback.isPlaying ? 'PREVIEW_Animation_Pause' : 'PREVIEW_Animation_Play')}
            </Button>
            <Button tip={t('PREVIEW_Animation_Stop_TT')} onclick={() => act({ kind: 'Stop' })}>
              {t('PREVIEW_Animation_Stop')}
            </Button>
            <Checkbox
              checked={playback.isLooping}
              label={t('PREVIEW_Animation_Loop')}
              onchange={(value) => act({ kind: 'SetLooping', value })}
            />
            <span>{t('PREVIEW_Animation_Speed')}</span>
            <RangeField
              value={Number(playback.speed.toFixed(2))}
              range={{ min: 0.05, max: 2, step: 0.01 }}
              label={t('PREVIEW_Animation_Speed')}
              live
              bare
              onchange={(value) => act({ kind: 'SetSpeed', value })}
            />
          </div>
        </Part>
      {/if}
      <section aria-label={t('PREVIEW_Animation_Panel')}>
        <h3>
          <span {@attach tooltip(t('PREVIEW_Animation_List_TT'))}>{t('PREVIEW_Animation_List', entries.length)}</span>
        </h3>
        {#if panel.sharedFrom}<p>{t('PREVIEW_Animation_Shared', panel.sharedFrom)}</p>{/if}
        <input
          class="filter"
          type="text"
          bind:value={filter}
          placeholder={t('PREVIEW_Animation_Filter')}
          aria-label={t('PREVIEW_Animation_Filter')}
          {@attach tooltip(t('PREVIEW_Animation_Filter_TT'))}
        />
        <Cells
          items={shown}
          id={({ number }) => String(number)}
          label={t('PREVIEW_Animation_List', entries.length)}
          selected={playback?.animation == null ? undefined : String(playback.animation)}
          onselect={play}
        >
          {#snippet cell(entry)}
            <span class={{ unreadable: entry.isUnreadable }}>{entry.name}</span>
            {#if entry.isUnreadable}<span class="unreadable">{t('PREVIEW_Animation_Unreadable')}</span>{/if}
          {/snippet}
        </Cells>
      </section>
    {/if}
  </div>
{/if}

<style>
  .panel,
  section {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    min-height: 0;
  }

  .panel {
    height: 100%;
  }

  section {
    flex: 1;
  }

  h3,
  p {
    margin: 0;
  }

  h3 {
    border-bottom: 1px solid var(--kit-line);
    padding-bottom: 0.15rem;
    font-size: inherit;
    font-weight: 600;
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0.4rem 0.7rem;
  }

  .line :global(.number) {
    width: 5rem;
  }

  .time {
    font-variant-numeric: tabular-nums;
  }

  .unreadable {
    color: var(--kit-muted);
  }
</style>
