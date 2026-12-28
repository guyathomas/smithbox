<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, ColorField, ErrorPanel, RangeField, Section } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import type { Endpoint, RulerAction } from '../../../bindings/ed-maptools/overlays'
  import { run, useMaps } from '../../map/ui/shared.svelte'
  import Toggle from '../transform/Toggle.svelte'
  import { changed } from '../visibility/shared'
  import { measure } from './distance'
  import { l, ruler as r } from './shared'

  const { api, view } = useMaps()
  const config = liveSettings()
  const cfg = $derived(config.value)
  const page = resource(() => api.call('map/ruler/page', view.view), { outdated: (e) => changed(e, api, view.view) })
  const data = $derived(page.value)
  const result = $derived(measure(data?.start, data?.end))
  const endpoints = ['Start', 'End'] as const
  const axes = ['X', 'Y', 'Z'] as const
  const colors = ['Color', 'Selected_Color'] as const
  const field = (key: (typeof colors)[number]) => `MapEditor_Ruler_${key}` as const
  const position = (which: Endpoint) => (which === 'Start' ? data?.start : data?.end)
  function act(action: RulerAction) {
    if (!data) return
    const { instance, version } = data
    run(api.call('map/ruler/change', { view: view.view, instance, version, action }).finally(page.refresh))
  }
  function update(which: Endpoint, index: number, value: number) {
    const point = position(which)
    if (!point) return
    const next: [number, number, number] = [...point]
    next[index] = value
    act({ Set: [which, next] })
  }
</script>

<div class="tool">
  {#if page.error}
    <ErrorPanel error={page.error} compact onretry={page.refresh} />
  {:else if data}
    <p>{r('Description')}</p>
    <Section title={r('Measure_Header')}>
      {#if data.placing}
        <p role="status">{r(data.missed ? 'Status_Nothing_Hit' : 'Status_Placing_' + data.placing)}</p>
      {:else if data.version && !data.active}
        <Button onclick={() => act('Show')}>{l('ShowRuler')}</Button>
      {/if}
      <div class="line">
        <Button tip={r('Measure_TT')} onclick={() => act('Measure')}>{r('Measure')}</Button>
        <Button tip={r('Cancel_TT')} disabled={!data.placing} onclick={() => act('Cancel')}>{r('Cancel')}</Button>
        <Button tip={r('Clear_TT')} disabled={!data.start && !data.end} onclick={() => act('Clear')}>
          {r('Clear')}
        </Button>
      </div>
    </Section>
    <Section title={r('Distance_Header')}>
      {#if result}
        <strong>{r('Distance', result.distance)}</strong>
        <div>{r('Horizontal', result.horizontal)}</div>
        <div>{r('Vertical', result.vertical)}</div>
        <div>{r('Delta', ...result.delta)}</div>
      {:else}
        <p>{r('Distance_None')}</p>
      {/if}
    </Section>
    {#each endpoints as which (which)}
      <Section title={r(which + '_Header')}>
        {#if position(which)}
          <div class="coordinates">
            {#each axes as axis, i (axis)}
              <RangeField
                bare
                label={r(which + '_Header') + ' ' + axis}
                value={position(which)?.[i] ?? 0}
                range={{ step: 0.05, perUnit: 1000 }}
                onchange={(v) => update(which, i, v)}
              />
            {/each}
          </div>
        {:else}
          <p>{r('Point_Not_Set')}</p>
        {/if}
        <div class="line">
          <Button tip={r('Place_TT')} onclick={() => act({ Place: which })}>{r('Place')}</Button>
          <Button tip={r('Gizmo_TT')} disabled={!position(which)} onclick={() => act({ Gizmo: which })}>
            {r(data.selected === which ? 'Release_Gizmo' : 'Gizmo')}
          </Button>
          <Button tip={r('From_Selection_TT')} disabled={!data.selection} onclick={() => act({ FromSelection: which })}>
            {r('From_Selection')}
          </Button>
        </div>
      </Section>
    {/each}
    {#if cfg}
      <Section title={r('Display_Header')}>
        <span>{l('PointSize')}</span>
        <RangeField
          label={l('PointSize')}
          value={cfg.MapEditor_Ruler_Point_Size}
          range={{ min: 0.02, max: 2, step: 0.01, perUnit: 100 }}
          onchange={(v) => run(config.change({ MapEditor_Ruler_Point_Size: v }))}
        />
        {#each colors as key (key)}
          <div class="line">
            <span>{r(key)}</span>
            <ColorField
              label={r(key)}
              value={{ r: cfg[field(key)].X / 255, g: cfg[field(key)].Y / 255, b: cfg[field(key)].Z / 255, a: 1 }}
              oncommit={({ r, g, b }) => run(config.change({ [field(key)]: { X: r * 255, Y: g * 255, Z: b * 255 } }))}
            />
          </div>
        {/each}
        <Toggle {config} field="MapEditor_Ruler_Show_Label" label={r('Show_Label')} />
      </Section>
    {/if}
  {/if}
</div>

<style>
  .tool {
    height: 100%;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.5rem;
  }
  p {
    margin: 0.15rem 0;
  }
  .line {
    display: flex;
    gap: 0.4rem;
    align-items: center;
    flex-wrap: wrap;
  }
  .coordinates {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.25rem;
  }
</style>
