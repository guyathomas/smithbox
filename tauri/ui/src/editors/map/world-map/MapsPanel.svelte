<!-- The maps that were picked on the world map, and what is shown of it. -->
<script lang="ts">
  import { useProject, resource } from '$lib/api'
  import { Alias, Button, Checkbox, Section, t } from '$lib/kit'
  import type { WorldMapTile } from '../../../bindings/ed-maptools/world_map'
  import { isOf, run } from '../ui/shared.svelte'
  import { mouseText, type WorldMapSettings, type WorldMapState } from './state.svelte'

  interface Props {
    form: WorldMapState
    view: number
    maps: readonly WorldMapTile[]
    settings: WorldMapSettings
    hasUnderground: boolean
    /** Only Nightreign has several maps at one place. */
    hasVariants: boolean
  }
  let { form, view, maps, settings, hasUnderground, hasVariants }: Props = $props()

  const api = useProject()
  const loaded = resource(() => api.call('map/maps', { view }), {
    outdated: (event) => isOf(event, api.id) || (event.kind === 'files-changed' && event.project === api.id),
  })
  const isLoaded = (name: string) => loaded.value?.some((map) => map.name === name && map.state === 'Open') ?? false
  const load = (name: string) => run(api.call('map/load-all', { view, maps: [name], preferred: name }))
  const hint = $derived(mouseText('MapEditor_Select_Map_In_World_Map'))

  const shown = [
    ['WorldMapDisplayTiles', 'MAP_MapInfo_Display_Tiles'],
    ['WorldMapDisplaySmallTiles', 'MAP_MapInfo_Display_Small'],
    ['WorldMapDisplayMediumTiles', 'MAP_MapInfo_Display_Medium'],
    ['WorldMapDisplayLargeTiles', 'MAP_MapInfo_Display_Large'],
  ] as const
</script>

{#snippet toggle(
  key: (typeof shown)[number][0] | 'WorldMapFilter_RestrictBySource' | 'WorldMapDisplayUnderground',
  text: string,
)}
  <Checkbox
    checked={settings.values?.[key] ?? false}
    tip={t(`${text}_TT`)}
    onchange={(checked) => settings.set({ [key]: checked })}
  >
    {t(text)}
  </Checkbox>
{/snippet}

<p>{t('MAP_MapInfo_WorldMap_Description', hint)}</p>
<Section title={t('MAP_MapInfo_Selected_Tiles_Header')} tip={t('MAP_MapInfo_Selected_Tiles_Header_TT', hint)}>
  {#each form.selected as name (name)}
    {const alias = $derived(maps.find((map) => map.name === name)?.alias)}
    <div class="map">
      <span>
        {name}{#if alias}{' '}<Alias text={alias} />{/if}
      </span>
      <Button
        disabled={isLoaded(name)}
        tip={t('MAP_MapInfo_Selected_Tiles_Load_TT', name)}
        aria-label={`${t(isLoaded(name) ? 'MAP_MapInfo_Selected_Tiles_Loaded' : 'MAP_MapInfo_Selected_Tiles_Load')} ${name}`}
        onclick={() => load(name)}
      >
        {t(isLoaded(name) ? 'MAP_MapInfo_Selected_Tiles_Loaded' : 'MAP_MapInfo_Selected_Tiles_Load')}
      </Button>
    </div>
  {:else}
    <p class="muted">{t('MAP_MapInfo_Selected_Tiles_None', hint)}</p>
  {/each}
</Section>
<Section title={t('MAP_MapInfo_Tile_Display_Header')} tip={t('MAP_MapInfo_Tile_Display_Header_TT')}>
  {#each settings.values?.WorldMapDisplayTiles ? shown : shown.slice(0, 1) as [key, text] (key)}
    {@render toggle(key, text)}
  {/each}
  {#if hasVariants}{@render toggle('WorldMapFilter_RestrictBySource', 'MAP_MapInfo_Filter_Restrict')}{/if}
</Section>
{#if hasUnderground}
  <Section title={t('MAP_MapInfo_Map_Display_Header')} tip={t('MAP_MapInfo_Map_Display_Header_TT')}>
    {@render toggle('WorldMapDisplayUnderground', 'MAP_MapInfo_Display_Underground')}
  </Section>
{/if}

<style>
  p {
    margin: 0;
  }

  .muted {
    color: var(--kit-muted);
  }

  .map {
    display: grid;
    gap: 0.2rem;
    margin-bottom: 0.4rem;
  }
</style>
