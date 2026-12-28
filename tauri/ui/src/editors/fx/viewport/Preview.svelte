<script lang="ts">
  import { useProject } from '$lib/api'
  import {
    Button,
    Checkbox,
    EmptyState,
    ErrorPanel,
    IconButton,
    RangeField,
    Section,
    Select,
    t,
    type Range,
  } from '$lib/kit'
  import { settingsOf, useView } from '$lib/shell'
  import { run } from '../ui/shared.svelte'
  import { usePlayback } from './playback.svelte'
  import { externalName, filters, l } from './controls'

  const api = useProject()
  const view = useView()
  const playback = usePlayback()
  const player = $derived(playback.active)
  const status = $derived(player?.status)
  const picture = $derived(player?.picture)
  const active = $derived(picture?.doc != null)
  const numbers = [
    'FxEditor_Viewport_Billboard_Brightness',
    'FxEditor_Viewport_Light_Brightness',
    'FxEditor_Preview_Motion_Speed',
    'FxEditor_Preview_Swing_Radius',
    'FxEditor_Preview_Swing_Speed',
    'FxEditor_Preview_Wind_Yaw',
    'FxEditor_Preview_Wind_Strength',
    'FxEditor_Playback_Length',
    'FxEditor_Playback_Speed',
  ] as const
  const switches = [
    'FxEditor_Viewport_Auto_Frame',
    'FxEditor_Live_Preview',
    'FxEditor_Preview_Motion_Follow',
    'FxEditor_Preview_Effect_Forces',
    'FxEditor_Preview_Wind',
    'FxEditor_Playback_Loop',
    ...Object.values(filters),
  ] as const
  const prefs = settingsOf([...numbers, ...switches, 'FxEditor_Preview_Motion'])
  const values = $derived(prefs.values)
  const mode = $derived(values.FxEditor_Preview_Motion ?? 0)
  const length = $derived(Math.min(600, Math.max(0.1, values.FxEditor_Playback_Length ?? 5)))
  const motion = $derived(
    ['Still', 'Forward', 'Swing'].map((item, id) => ({ value: String(id), label: l('Motion_' + item) })),
  )
  let next = $state(1)

  function toggle(key: (typeof switches)[number], value: boolean) {
    if (key === 'FxEditor_Live_Preview' && !value) run(api.call('live/cancel', { editor: 'fx', view: view.view }))
    prefs.set({ [key]: value })
  }

  function numberText(name: string, value: number) {
    return l(name + '_Format').replace(/%\.(\d)f/, (_, digits: string) => value.toFixed(Number(digits)))
  }
  function external(id: number, value: number | null) {
    return player?.send({ kind: 'external', id, value })
  }
</script>

{#snippet check(label: string, key: (typeof switches)[number])}
  <Checkbox checked={values[key] ?? false} tip={l(label + '_TT')} onchange={(v) => toggle(key, v)}>{l(label)}</Checkbox>
{/snippet}

{#snippet numeric(label: string, key: (typeof numbers)[number], fallback: number, range: Range, format = false)}
  <div class="pair" title={l(label + '_TT')}>
    <span>{format ? numberText(label, values[key] ?? fallback) : l(label + '_Header')}</span>
    <RangeField
      label={format ? l(label + '_TT') : l(label + '_Header')}
      value={values[key] ?? fallback}
      {range}
      bare
      onchange={(v) => prefs.set({ [key]: v })}
    />
  </div>
{/snippet}

{#if !player}
  <EmptyState title={t('VIEWPORT_Editor_Loading')} />
{:else}
  <div class="fx-controls">
    <Section title={l('Simulation_Header')} tip={l('Simulation_Header_TT')}>
      {#if player.error}<ErrorPanel compact error={player.error} />{/if}
      {#if !status || !active}
        <p>{l('Status_None')}</p>
      {:else if status.error}
        <p class="warning">{l('Status_Error', status.error)}</p>
      {:else}
        <p>
          {status.finished
            ? l('Status_Finished')
            : status.terminated
              ? l('Status_Terminated')
              : l('Status_State', status.state)}
        </p>
        <p>{l('Status_Counts', status.particles, status.nodes)}</p>
        {#if status.cap}<p class="warning">{l('Status_Limit', ...status.cap)}</p>{/if}
        {#if status.proxyMissing}<p class="warning">{l('Status_Proxy_Missing')}</p>{/if}
        <Button
          disabled={status.terminated || status.finished}
          tip={l('Terminate_TT')}
          onclick={() => void player?.send({ kind: 'terminate' })}
        >
          {l('Terminate')}
        </Button>
      {/if}
    </Section>
    <Section title={l('Playback_Header')} tip={l('Playback_Header_TT')}>
      <div class="toolbar">
        <Button
          disabled={!active}
          tip={l('PlayPause_TT')}
          onclick={() => void player?.send({ kind: 'playing', value: !status?.playing })}
        >
          {l(status?.playing ? 'Pause' : 'Play')}
        </Button>
        <Button disabled={!active} tip={l('Restart_TT')} onclick={() => void player?.send({ kind: 'restart' })}>
          {l('Restart')}
        </Button>
        <Button
          disabled={!active}
          tip={l('Frame_TT')}
          onclick={() => void player?.send({ kind: 'frame', selected: false })}
        >
          {l('Frame')}
        </Button>
      </div>
      <div class="time">
        <input
          type="range"
          min="0"
          max={length}
          step="0.001"
          disabled={!active}
          value={status?.time ?? 0}
          aria-label={l('Time_Header')}
          title={l('Time_TT')}
          oninput={(event) => void player?.seek(event.currentTarget.valueAsNumber)}
        />
        <span>{(status?.time ?? 0).toFixed(2)} s</span>
      </div>
      {@render numeric('Length', 'FxEditor_Playback_Length', 5, { min: 0.1, max: 600, step: 0.5 })}
      {@render numeric('Speed', 'FxEditor_Playback_Speed', 1, { min: 0.01, max: 10, relative: true })}
      <div class="flags">
        {@render check('Loop', 'FxEditor_Playback_Loop')}
        {@render check('Auto_Frame', 'FxEditor_Viewport_Auto_Frame')}
        {@render check('Live_Preview', 'FxEditor_Live_Preview')}
      </div>
    </Section>
    <Section title={l('Motion_Header')} tip={l('Motion_Header_TT')}>
      <Select
        value={String(mode)}
        options={motion}
        label={l('Motion_Header')}
        onselect={(id) => prefs.set({ FxEditor_Preview_Motion: Number(id) })}
      />
      {#if mode === 1}
        {@render numeric(
          'Motion_Speed',
          'FxEditor_Preview_Motion_Speed',
          5,
          { min: 0.1, max: 100, relative: true },
          true,
        )}
      {:else if mode === 2}
        {@render numeric(
          'Swing_Radius',
          'FxEditor_Preview_Swing_Radius',
          1,
          { min: 0.1, max: 10, relative: true },
          true,
        )}
        {@render numeric(
          'Swing_Speed',
          'FxEditor_Preview_Swing_Speed',
          360,
          { min: 10, max: 2000, relative: true },
          true,
        )}
      {/if}
      {#if mode}{@render check('Motion_Follow', 'FxEditor_Preview_Motion_Follow')}{/if}
    </Section>
    <Section title={l('Forces_Header')} tip={l('Forces_Header_TT')}>
      <div class="flags">
        {@render check('Effect_Forces', 'FxEditor_Preview_Effect_Forces')}
        {@render check('Wind', 'FxEditor_Preview_Wind')}
      </div>
      {#if values.FxEditor_Preview_Wind}
        {@render numeric('Wind_Yaw', 'FxEditor_Preview_Wind_Yaw', 0, { min: -180, max: 180, step: 1 }, true)}
        {@render numeric(
          'Wind_Strength',
          'FxEditor_Preview_Wind_Strength',
          10,
          { min: 0.1, max: 100, relative: true },
          true,
        )}
      {/if}
      {#if status && (status.volumes || values.FxEditor_Preview_Wind)}<p>{l('Forces_Active', status.volumes)}</p>{/if}
    </Section>
    <Section title={l('State_Header')} tip={l('State_Header_TT')}>
      <RangeField
        label={l('State_Header')}
        value={picture?.state ?? 0}
        disabled={!active || (picture?.states ?? 0) < 2}
        range={{ min: 0, max: Math.max(0, (picture?.states ?? 1) - 1), perUnit: 1 }}
        onchange={(state) => api.call('fx/view/preview-state', { view: view.view, state })}
      />
    </Section>
    <Section title={l('External_Header')} tip={l('External_Header_TT')}>
      {#each status?.external ?? [] as [id, value] (id)}
        <div class="pair">
          <span title={l('External_Id_TT', id)}>{externalName(id)}</span>
          <RangeField bare label={externalName(id)} {value} range={{ step: 0.1 }} onchange={(v) => external(id, v)}>
            <IconButton plain icon="Minus" label={l('External_Remove_TT')} onclick={() => void external(id, null)} />
          </RangeField>
        </div>
      {/each}
      <div class="new">
        <RangeField
          label={l('External_New_TT')}
          value={next}
          range={{ min: 0, max: 2147483647, perUnit: 1 }}
          bare
          onchange={(value) => (next = value)}
        />
        <IconButton
          icon="Plus"
          disabled={status?.external.some(([id]) => id === next) ?? false}
          label={l('External_Add_TT')}
          onclick={() => void external(next, 0)}
        />
      </div>
    </Section>
    <Section title={l('Display_Header')} tip={l('Display_Header_TT')}>
      <div class="flags">
        {#each Object.entries(filters) as [name, key] (key)}
          {@render check('Display_' + name, key)}
        {/each}
      </div>
      {@render numeric('Brightness', 'FxEditor_Viewport_Billboard_Brightness', 1, {
        min: 0.01,
        max: 10,
        relative: true,
      })}
      {@render numeric('Light_Brightness', 'FxEditor_Viewport_Light_Brightness', 1, {
        min: 0.001,
        max: 100,
        relative: true,
      })}
      {#if status && active && picture}
        <p>{l('Display_Count', picture.nodes, picture.shapes)}</p>
        <p>{l('Billboard_Count', status.stats.billboards, status.stats.batches)}</p>
        <p>
          {l('Other_Count', status.stats.segments, status.stats.models, status.stats.drawnLights, status.stats.lights)}
        </p>
        {#if picture.missing.length}
          <p class="warning">
            {picture.missing
              .slice(0, 8)
              .map((name) => t('FX_EffectList_Missing_Effect', name))
              .join(', ')}
          </p>
        {/if}
        {#each picture.unmapped as [name, count] (name)}<p class="warning">{name} × {count}</p>{/each}
      {/if}
    </Section>
  </div>
{/if}

<style>
  .fx-controls {
    min-height: 0;
    height: 100%;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 0.95em;
    padding: 0.5em;
  }
  .toolbar,
  .flags,
  .time,
  .new {
    display: flex;
    gap: 0.4em 0.75em;
    flex-wrap: wrap;
    align-items: center;
    margin: 0.3em 0;
  }
  .time,
  .new {
    flex-wrap: nowrap;
  }
  .time input {
    min-width: 2em;
    flex: 1;
    accent-color: var(--accent);
  }
  .time span {
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .pair {
    display: grid;
    grid-template-columns: minmax(6em, 1fr) minmax(6em, 1fr);
    gap: 0.6em;
    align-items: center;
    margin: 0.35em 0;
  }
  p {
    margin: 0.35em 0;
    overflow-wrap: anywhere;
  }
  .warning {
    color: var(--warning);
  }
</style>
