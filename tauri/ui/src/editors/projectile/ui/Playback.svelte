<script lang="ts">
  import { Button, Checkbox, ContextMenu, ErrorPanel, RangeField, Section, tooltip, type MenuItem } from '$lib/kit'
  import { keyText, settingsOf } from '$lib/shell'
  import type { PlaybackControl, TrackInfo } from '../../../bindings/ed-projectile/projectile_sim'
  import { usePlayer } from './player.svelte'
  import { color } from './controls'
  import { l, run, useSimulation } from './shared.svelte'
  import Setup from './Setup.svelte'

  const sim = useSimulation()
  const { api, answer } = sim
  const shown = $derived(sim.shown)
  const row = $derived(shown?.row)
  const current = usePlayer()
  const player = $derived(current.active)
  const status = $derived(player?.status?.simulation === shown?.simulation ? player?.status : undefined)
  const picture = $derived(player?.picture?.simulation === shown?.simulation ? player?.picture : undefined)
  const time = $derived(status?.time ?? shown?.time ?? 0)
  const playing = $derived(status?.playing ?? shown?.playing)
  const prefs = settingsOf([
    'ProjectileEditor_Auto_Play_On_Select',
    'ProjectileEditor_Loop',
    'ProjectileEditor_Speed',
    'ProjectileEditor_Display_Fx',
  ])
  const values = $derived(prefs.values)
  function send(control: PlaybackControl) {
    if (player) run(player.control(control))
    else run(api.call('projectile/play', control))
  }
  function trackMenu(track: TrackInfo): MenuItem[] {
    if (track.row == null || !shown?.bullets) return []
    return [
      {
        label: l('Show_Bullet'),
        tip: l('Show_Bullet_TT'),
        disabled: track.row === row?.row,
        onselect: () => {
          if (track.row != null) sim.select(track.row)
        },
      },
      {
        label: l('Open_In_Param_Editor'),
        tip: l('Open_In_Param_Editor_TT'),
        onselect: () => {
          if (shown?.bullets) sim.open(shown.bullets.name, track.id)
        },
      },
    ]
  }
</script>

{#if answer.error && !shown}<ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if shown}
  <div class="playback">
    <Section title={l('Header_Bullet')}>
      {#if row}<p>{row.label}</p>{/if}
      {#if shown.problem}<p class="note">{shown.problem}</p>{/if}
      {#if row && shown.spellBullets.length}
        <strong>{l('Spell_Bullets')}</strong>
        {#each shown.spellBullets as bullet (bullet.id)}
          <Checkbox
            checked={bullet.enabled}
            onchange={(enabled) => api.call('projectile/spell-bullet', { row: row.row, bullet: bullet.id, enabled })}
          >
            {bullet.label}
          </Checkbox>
        {/each}
      {/if}
    </Section>
    {#if row}
      {#if shown.simulated}
        <Section title={l('Playback_Time_Header')} tip={l('Playback_Time_Header_TT')}>
          <div class="scrub">
            <input
              type="range"
              aria-label={l('Playback_Time_Header')}
              min="0"
              max={shown.duration}
              step="any"
              value={time}
              oninput={(event) => send({ kind: 'Seek', time: event.currentTarget.valueAsNumber })}
            />
            <span>{time.toFixed(2)} / {shown.duration.toFixed(2)} s</span>
          </div>
          <div class="actions">
            <Button
              icon={playing ? 'Pause' : 'Play'}
              tip={l('Play_Pause_TT', keyText('ProjectileEditor_Toggle_Playback'))}
              onclick={() => send({ kind: 'Toggle' })}
            >
              {l(playing ? 'Pause' : 'Play')}
            </Button>
            <Button icon="Stop" onclick={() => send({ kind: 'Stop' })}>{l('Stop')}</Button>
            <Button icon="Expand" tip={l('Frame_TT')} disabled={!player} onclick={() => player?.frame()}>
              {l('Frame')}
            </Button>
          </div>
          <Checkbox
            checked={values.ProjectileEditor_Auto_Play_On_Select ?? true}
            tip={l('Auto_Play_On_Select_TT')}
            onchange={(v) => prefs.set({ ProjectileEditor_Auto_Play_On_Select: v })}
          >
            {l('Auto_Play_On_Select')}
          </Checkbox>
        </Section>
        <Section title={l('Playback_Options_Header')}>
          <Checkbox
            checked={values.ProjectileEditor_Loop ?? true}
            onchange={(v) => prefs.set({ ProjectileEditor_Loop: v })}
          >
            {l('Loop')}
          </Checkbox>
          <div class="scrub">
            <span>{l('Speed')}</span>
            <RangeField
              label={l('Speed')}
              value={values.ProjectileEditor_Speed ?? 1}
              range={{ min: 0.05, max: 2, step: 0.01, perUnit: 100 }}
              bare
              onchange={(v) => prefs.set({ ProjectileEditor_Speed: v })}
            />
          </div>
        </Section>
        <Section title={l('Playback_Effects_Header')} tip={l('Playback_Effects_Header_TT')}>
          {#if status?.error}<ErrorPanel compact error={status.error} />
          {:else if values.ProjectileEditor_Display_Fx === false}<p class="note">{l('Effects_Off')}</p>
          {:else if !picture}<p class="note">{l('Effects_Indexing')}</p>
          {:else if !picture.effectsAvailable}<p class="note">{l('Effects_Need_Fx_Editor')}</p>
          {:else}
            <p>{l('Effects_Status', picture.effects, status?.stats.active ?? 0, status?.stats.particles ?? 0)}</p>
            {#if picture.missing.length}<p class="note" title={picture.missing.join(', ')}>
                {l('Effects_Missing', picture.missing.length)}
              </p>{/if}
          {/if}
        </Section>
      {/if}
      <Setup setup={shown.setup} />
      {#if shown.notes.length}
        <Section title={l('Header_Warnings')}>
          {#each shown.notes as note, i (i)}<p class="warn">{note}</p>{/each}
        </Section>
      {/if}
      {#if shown.tracks.length}
        <Section title={l('Header_Projectiles')} tip={l('Header_Projectiles_TT')}>
          <div class="tracks">
            {#each shown.tracks as track, i (i)}
              <ContextMenu label={track.label} items={() => trackMenu(track)}>
                <button
                  class="track"
                  type="button"
                  style:color={color(track.color)}
                  style:opacity={time >= track.start && time <= track.end ? 1 : 0.5}
                  {@attach tooltip(track.description)}
                  onclick={() => send({ kind: 'Seek', time: track.start })}
                >
                  {track.label}
                </button>
              </ContextMenu>
            {/each}
          </div>
        </Section>
      {/if}
    {/if}
  </div>
{/if}

<style>
  .playback {
    display: grid;
    gap: 0.5rem;
    padding: 0.4rem;
  }
  p {
    margin: 0.15rem 0;
    overflow-wrap: anywhere;
  }
  .note {
    color: var(--kit-muted);
  }
  .warn {
    color: var(--kit-warning);
  }
  .scrub,
  .actions {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    flex-wrap: wrap;
    margin: 0.2rem 0;
  }
  .scrub span {
    font-variant-numeric: tabular-nums;
  }
  input[type='range'] {
    flex: 1;
    min-width: 7rem;
  }
  .tracks {
    max-height: 20rem;
    overflow: auto;
  }
  .track {
    display: block;
    width: 100%;
    font: inherit;
    text-align: left;
    padding: 0.25rem;
    border: 0;
    background: none;
    cursor: pointer;
  }
  .track:hover,
  .track:focus-visible {
    background: var(--kit-line);
  }
</style>
