<!-- A release on the density grip commits one change, avoiding a new scatter on every pointer move. -->
<script lang="ts">
  import { Checkbox, Dialog, RangeField, t } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import { run } from './shared.svelte'

  let { open = $bindable() }: { open: boolean } = $props()
  const settings = liveSettings()
  const config = $derived(settings.value)
</script>

{#if config}
  <Dialog bind:open title={t('MAP_Dressing')} width={26}>
    <div class="options">
      <Checkbox
        checked={config.MapEditor_BasicFilter_Grass}
        onchange={(checked) => run(settings.change({ MapEditor_BasicFilter_Grass: checked }))}
      >
        {t('MAP_Dressing_Grass')}
      </Checkbox>
      <div class="setting">
        <span>{t('MAP_Dressing_Density')}</span>
        <RangeField
          label={t('MAP_Dressing_Density')}
          value={config.MapEditor_Grass_Density}
          range={{ min: 0.1, max: 4, step: 0.01, perUnit: 100 }}
          onchange={(density) => settings.change({ MapEditor_Grass_Density: density })}
        />
      </div>
      <Checkbox
        checked={config.MapEditor_BasicFilter_EdgePoint}
        onchange={(checked) => run(settings.change({ MapEditor_BasicFilter_EdgePoint: checked }))}
      >
        {t('MAP_Dressing_Edge')}
      </Checkbox>
      <div class="setting">
        <span>{t('MAP_Dressing_Points')}</span>
        <RangeField
          label={t('MAP_Dressing_Points')}
          value={config.Viewport_Edge_Point_Size}
          range={{ min: 0.01, relative: true }}
          onchange={(size) => settings.change({ Viewport_Edge_Point_Size: size })}
        />
        <span>{t('MAP_Dressing_Radius')}</span>
        <RangeField
          label={t('MAP_Dressing_Radius')}
          value={config.Viewport_Edge_Segment_Radius}
          range={{ min: 0.005, relative: true }}
          onchange={(radius) => settings.change({ Viewport_Edge_Segment_Radius: radius })}
        />
      </div>
      <Checkbox
        checked={config.MapEditor_BasicFilter_Wall}
        onchange={(checked) => run(settings.change({ MapEditor_BasicFilter_Wall: checked }))}
      >
        {t('MAP_Dressing_Walls')}
      </Checkbox>
      <div class="walls">
        <Checkbox
          checked={config.MapEditor_Wall_Display_Cells}
          onchange={(checked) => run(settings.change({ MapEditor_Wall_Display_Cells: checked }))}
        >
          {t('MAP_Dressing_Cells')}
        </Checkbox>
        <Checkbox
          checked={config.MapEditor_Wall_Display_NoJump}
          onchange={(checked) => run(settings.change({ MapEditor_Wall_Display_NoJump: checked }))}
        >
          {t('MAP_Dressing_NoJump')}
        </Checkbox>
      </div>
    </div>
  </Dialog>
{/if}

<style>
  .options,
  .setting,
  .walls {
    display: grid;
    gap: 0.6rem;
  }
  .setting,
  .walls {
    margin-inline-start: 1.25rem;
    margin-block-end: 0.35rem;
    align-items: center;
  }
  .setting {
    grid-template-columns: minmax(8rem, auto) minmax(0, 1fr);
  }
</style>
