<script lang="ts">
  import { Checkbox, ColorField, RangeField, Section, t, type Color } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import { report } from '$lib/shell'
  const run = (p: Promise<unknown>) => void p.catch(report)
  import { l, hint } from './shared'

  let { wall = false, model = false }: { wall?: boolean; model?: boolean } = $props()
  const edgeFilter = $derived(model ? 'ModelEditor_DisplayEdgePoints' : 'MapEditor_BasicFilter_EdgePoint')
  const settings = liveSettings()
  const config = $derived(settings.value)
  const edges = ['Grapple', 'Pull', 'Hang', 'Hug', 'Selected', 'Hover'] as const
  const walls = ['Fill', 'None', 'Other_Collision', 'Hover', 'NoJump'] as const
  const colors = $derived(
    wall
      ? walls.map((name) => ({
          key: `Viewport_Wall_${name}_Color` as const,
          label: hint(name === 'NoJump' ? 'NoJumpColor' : name),
        }))
      : edges.map((name) => ({ key: `Viewport_Edge_${name}_Color` as const, label: l('Color_' + name) })),
  )
  function apply(color: Color, key: (typeof colors)[number]['key']) {
    return settings.change({
      [key]: { X: Math.round(255 * color.r), Y: Math.round(255 * color.g), Z: Math.round(255 * color.b) },
    })
  }
</script>

{#if config}
  {#if wall}
    <Checkbox
      checked={config.MapEditor_BasicFilter_Wall}
      onchange={(v) => run(settings.change({ MapEditor_BasicFilter_Wall: v }))}
    >
      {t('MAP_Dressing_Walls')}
    </Checkbox>
    <Checkbox
      checked={config.MapEditor_Wall_Display_Cells}
      onchange={(v) => run(settings.change({ MapEditor_Wall_Display_Cells: v }))}
    >
      {t('MAP_Dressing_Cells')}
    </Checkbox>
    <Checkbox
      checked={config.MapEditor_Wall_Display_NoJump}
      onchange={(v) => run(settings.change({ MapEditor_Wall_Display_NoJump: v }))}
    >
      {t('MAP_Dressing_NoJump')}
    </Checkbox>
  {:else}
    <Checkbox checked={config[edgeFilter]} onchange={(v) => run(settings.change({ [edgeFilter]: v }))}>
      {l('Show_Points')}
    </Checkbox>
    {#if !config[edgeFilter]}<p>{l('Points_Hidden')}</p>{/if}
  {/if}
  <Section title={l('Display_Header')} open={false}>
    {#if wall}
      <div class="size">
        <span>{hint('Opacity')}</span>
        <RangeField
          label={hint('Opacity')}
          value={config.Viewport_Wall_Alpha}
          range={{ min: 0, max: 100, step: 1 }}
          onchange={(v) => settings.change({ Viewport_Wall_Alpha: v })}
        />
      </div>
    {:else}
      <div class="size">
        <span>{t('MAP_Dressing_Points')}</span>
        <RangeField
          label={t('MAP_Dressing_Points')}
          value={config.Viewport_Edge_Point_Size}
          range={{ min: 0.01, relative: true }}
          onchange={(v) => settings.change({ Viewport_Edge_Point_Size: v })}
        />
        <span>{t('MAP_Dressing_Radius')}</span>
        <RangeField
          label={t('MAP_Dressing_Radius')}
          value={config.Viewport_Edge_Segment_Radius}
          range={{ min: 0.005, relative: true }}
          onchange={(v) => settings.change({ Viewport_Edge_Segment_Radius: v })}
        />
      </div>
    {/if}
    <div class="colors">
      {#each colors as { key, label } (key)}
        {const value = $derived(config[key])}
        <div class="color">
          <ColorField
            {label}
            value={{ r: value.X / 255, g: value.Y / 255, b: value.Z / 255, a: 1 }}
            target={key}
            oncommit={apply}
          />
          {label}
        </div>
      {/each}
    </div>
  </Section>
{/if}

<style>
  .colors,
  .size {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(8rem, 1fr));
    gap: 0.35rem;
    margin: 0.4rem 0;
    align-items: center;
  }
  .size {
    grid-template-columns: auto minmax(4rem, 1fr);
  }
  .color {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }
  p {
    color: var(--text-muted);
    margin: 0.35rem 0;
  }
</style>
