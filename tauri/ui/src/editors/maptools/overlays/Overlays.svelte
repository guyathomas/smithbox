<script lang="ts">
  import { Button, Checkbox, ColorField, ErrorPanel, RangeField, Section, TextField } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import type { Sense } from '../../../bindings/ed-maptools/overlays'
  import { run, useMaps } from '../../map/ui/shared.svelte'
  import Toggle from '../transform/Toggle.svelte'
  import { act, guides, l, patrol, tile } from './shared'
  import Slice from './Slice.svelte'
  import Effects from './Effects.svelte'

  const { api, view } = useMaps()
  const config = liveSettings()
  const cfg = $derived(config.value)
  const page = guides(api, () => view.view)
  const data = $derived(page.value)
  const sizes = ['Small', 'Medium', 'Large'] as const
  const senses = [
    ['Sight', 'sight'],
    ['Listen', 'listen'],
    ['Smell', 'smell'],
  ] as const
  const ranges = $derived(
    senses.flatMap(([sense, key]) => {
      const range = data?.radii?.[key]
      return range ? [{ sense, range }] : []
    }),
  )
  const props = $derived(cfg?.QuickView_TargetProperties ?? [])
  const compass = ['CompassSize', 'CompassOffset', 'CompassNorthOffset'] as const
  const colorKey = (size: (typeof sizes)[number]) => `MapEditor_Tile_Outline_${size}_Color` as const
  function toggle(sense: Sense) {
    act(api, view.view, { Toggle: sense })
  }
  function changeList(next: string[]) {
    run(config.change({ QuickView_TargetProperties: next }))
  }
</script>

<div class="tool">
  {#if page.error}
    <ErrorPanel error={page.error} onretry={page.refresh} compact />
  {:else if data && cfg}
    {#if data.patrol !== null}
      <Section title={patrol('')}>
        <Checkbox checked={data.patrol} onchange={(on) => act(api, view.view, { Patrol: on })}>
          {patrol('_Action_Display_TT')}
        </Checkbox>
      </Section>
    {/if}
    {#if data.radii}
      <Section title={l('Radii')}>
        {#if !ranges.length}
          <p>{l('SelectEnemy')}</p>
        {/if}
        {#each ranges as { sense, range } (sense)}
          <Checkbox checked={range.shown} onchange={() => toggle(sense)}>
            {l(sense)} · {l('Range', range.usable, range.min, range.max)}
          </Checkbox>
        {/each}
        <Button disabled={!data.spheres} onclick={() => act(api, view.view, 'Clear')}>
          {l('Clear', data.spheres)}
        </Button>
      </Section>
    {/if}
    {#if data.tiles}
      <Section title={tile('Colors_Header')}>
        <Toggle {config} field="MapEditor_Display_Tile_Outlines" label={l('Outlines')} />
        {#each sizes as size (size)}
          <div class="line">
            <span>{tile(size + '_Color')}</span>
            <ColorField
              label={tile(size + '_Color')}
              value={{
                r: cfg[colorKey(size)].X / 255,
                g: cfg[colorKey(size)].Y / 255,
                b: cfg[colorKey(size)].Z / 255,
                a: 1,
              }}
              oncommit={({ r, g, b }) =>
                run(config.change({ [colorKey(size)]: { X: r * 255, Y: g * 255, Z: b * 255 } }))}
            />
          </div>
        {/each}
      </Section>
    {/if}
    <Slice {config} />
    <Effects {config} />
    <Section title={l('Quick')}>
      <Toggle {config} field="QuickView_DisplayTooltip" label={l('ShowProperties')} />
      {#each props as prop, i (i)}
        <div class="line">
          <TextField
            value={prop}
            target={i}
            label={l('Property', i + 1)}
            oncommit={(text) => changeList(props.map((p, j) => (i === j ? text : p)))}
          />
          <Button onclick={() => changeList(props.filter((_, j) => i !== j))}>{l('Remove')}</Button>
        </div>
      {/each}
      <div class="actions">
        <Button onclick={() => changeList([...props, ''])}>{l('Add')}</Button>
        <Button onclick={() => changeList([''])}>{l('Reset')}</Button>
      </div>
    </Section>
    <Section title={l('Compass')}>
      <Toggle {config} field="DisplayCompass" label={l('ShowCompass')} />
      {#each compass as field (field)}
        <div class="line">
          <span>{l(field)}</span>
          <RangeField
            label={l(field)}
            value={cfg[field]}
            range={field === 'CompassNorthOffset'
              ? { step: 1, perUnit: 10 }
              : { min: field === 'CompassSize' ? 1 : 0, perUnit: 1 }}
            onchange={(v) => run(config.change({ [field]: v }))}
          />
        </div>
      {/each}
    </Section>
  {/if}
</div>

<style>
  .tool {
    padding: 0.5rem;
    display: grid;
    align-content: start;
    gap: 0.5rem;
    overflow: auto;
    height: 100%;
  }
  .line {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 0.5rem;
    align-items: center;
  }
  .actions {
    display: flex;
    gap: 0.4rem;
    flex-wrap: wrap;
  }
  p {
    margin: 0.2rem 0;
  }
</style>
