<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, ErrorPanel, RangeField, Section, t } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import { navigate } from '$lib/shell'
  import type { Action } from '../../../bindings/ed-maptools/live-preview'
  import { run, useMaps } from '../../map/ui/shared.svelte'
  import Toggle from '../transform/Toggle.svelte'

  let { config }: { config: LiveSettings } = $props()
  const { api, view, shared } = useMaps()
  const cfg = $derived(config.value)
  const enabled = $derived(cfg?.MapEditor_Display_Effects)
  const page = resource(() => {
    void enabled
    void shared.sceneRevision[view.view]
    return api.call('map/effects/page', view.view)
  })
  const data = $derived(page.value)
  const effects = (key: string, ...args: unknown[]) => t('MAP_Effects_' + key, ...args)
  function play(action: Action) {
    run(api.call('map/effects/action', { view: view.view, action }).then(page.refresh))
  }
  const sources = ['Sfx', 'WindSfx', 'MessageSfx'] as const
  $effect(() => {
    if (!enabled || !data?.supported || page.error || page.loading) return
    const next = setTimeout(page.refresh, 500)
    return () => clearTimeout(next)
  })
</script>

{#if page.error}
  <ErrorPanel error={page.error} compact onretry={page.refresh} />
{:else if cfg && data?.supported}
  <Section title={effects('Title')}>
    <Toggle {config} field="MapEditor_Display_Effects" label={effects('Display')} />
    {#if enabled && !data.available}
      <p>{effects('Disabled')}</p>
    {:else if enabled}
      <div class="line">
        {#if data.mode === 'Playing'}
          <Button onclick={() => play('Pause')}>{effects('Pause')}</Button>
        {:else}
          <Button onclick={() => play('Play')}>{effects(data.mode === 'Paused' ? 'Play' : 'Start')}</Button>
        {/if}
        <Button disabled={data.mode === 'Stopped'} onclick={() => play('Stop')}>{effects('Stop')}</Button>
        <Button onclick={() => play('Restart')}>{effects('Restart')}</Button>
      </div>
      <div class="number">
        <span>{effects('Speed')}</span>
        <RangeField
          label={effects('Speed')}
          value={data.speed}
          range={{ min: 0.1, max: 4, step: 0.1, perUnit: 100 }}
          onchange={(v) => play({ Speed: v })}
        />
      </div>
      {#each sources as name (name)}
        <Toggle {config} field={`MapEditor_Effects_${name}`} label={effects(name)} />
      {/each}
      {#if data.table}
        <Toggle
          {config}
          field="MapEditor_Effects_Assets"
          label={effects(data.table.startsWith('Asset') ? 'Assets' : 'Objects')}
        />
      {/if}
      <Toggle {config} field="MapEditor_Effects_Selected_Only" label={effects('Selected')} />
      {#if !cfg.MapEditor_Effects_Selected_Only}
        <div class="number">
          <span>{effects('Distance')}</span>
          <RangeField
            label={effects('Distance')}
            value={cfg.MapEditor_Effects_Max_Distance}
            range={{ min: 1, max: 5000, perUnit: 1 }}
            onchange={(v) => run(config.change({ MapEditor_Effects_Max_Distance: v }))}
          />
        </div>
      {/if}
      <div class="number">
        <span>{effects('Count')}</span>
        <RangeField
          label={effects('Count')}
          value={cfg.MapEditor_Effects_Max_Count}
          range={{ min: 1, max: 256, perUnit: 1 }}
          onchange={(v) => run(config.change({ MapEditor_Effects_Max_Count: v }))}
        />
      </div>
      {#if data.error}
        <p role="alert">{data.error}</p>
      {:else if data.mode === 'Stopped'}
        <p>{effects('Stopped')}</p>
      {:else}
        <p>{data.total ? effects('Status', data.total, data.playing, data.particles) : effects('Empty')}</p>
      {/if}
      {#if data.missing}
        <p>{effects('Missing', data.missing)}</p>
      {/if}
      {#if data.unreadable}
        <p>{effects('Unreadable', data.unreadable)}</p>
      {/if}
      {#each data.rows as row (`${row.object}-${row.slot}`)}
        <div class="line">
          <Button
            plain
            onclick={() => run(api.call('map/select', { view: view.view, objects: [row.object], mode: 'Replace' }))}
          >
            {row.name}
          </Button>
          <Button plain onclick={() => run(navigate('fx/select/' + row.effect, api.id))}>FX {row.effect}</Button>
          {#if row.row !== null && data.table}
            <Button plain onclick={() => run(navigate('param/select/-1/' + data?.table + '/' + row.row, api.id))}>
              {effects('Row', row.row)}
            </Button>
          {/if}
          {#if row.dummy >= 0}
            <span>{effects('Dummy', row.dummy)}</span>
          {/if}
        </div>
      {/each}
    {/if}
  </Section>
{/if}

<style>
  .number {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 0.5rem;
    align-items: center;
  }
  .line {
    display: flex;
    gap: 0.4rem;
    flex-wrap: wrap;
    align-items: center;
    overflow-wrap: anywhere;
  }
  p {
    margin: 0.25rem 0;
  }
</style>
