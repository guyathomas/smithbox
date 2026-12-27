<!-- What is painted into the map information of Elden Ring, and with what (`MapInfoEditor.DisplayPanel`). -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Button, Checkbox, confirm, Progress, RangeField, SearchField, Section, t, tooltip } from '$lib/kit'
  import { Job, keyText, report, saveWith } from '$lib/shell'
  import type { MapInfoState, MapInfoValue } from '../../../bindings/ed-maptools/world_map'
  import { NONE, mouseText, type PaintTool, type WorldMapSettings, type WorldMapState } from './state.svelte'

  interface Props {
    form: WorldMapState
    /** Undefined until it is read. */
    info: MapInfoState | undefined
    /** Null where the world map has no map information. */
    area: string | null
    palette: readonly MapInfoValue[] | undefined
    settings: WorldMapSettings
    undo: () => unknown
    redo: () => unknown
  }
  let { form, info, area, palette, settings, undo, redo }: Props = $props()

  const api = useProject()
  const id = $props.id()
  let search = $state('')
  let exact = $state(false)
  const found = resource(
    () =>
      search && area
        ? api.call('map/map-info/find', { area, layer: form.layer, search, exact })
        : Promise.resolve(undefined),
    { outdated: (event) => event.kind === 'doc-changed' && event.project === api.id },
  )
  const rows = $derived(
    palette?.filter((row) => row.id !== NONE && (!found.value || !search || found.value.includes(row.id))) ?? [],
  )
  const steps = resource(() => (info ? api.call('edit/steps', info.history) : Promise.resolve(undefined)), {
    outdated: (event) => event.kind === 'doc-changed' && event.project === api.id,
  })
  const reading = new Job<null>()
  const layer = $derived(info?.layers.find((known) => known.layer === form.layer))
  const chosen = $derived(palette?.find((row) => row.id === form.value))
  const chosenText = $derived(
    form.value === NONE
      ? t('MAP_MapInfo_Value_None', NONE)
      : chosen
        ? `${chosen.id} ${chosen.name}`.trim()
        : t('MAP_MapInfo_Value_No_Row', form.value),
  )
  const size = $derived(settings.values?.MapInfo_BrushSize ?? 1)

  const tools: { id: PaintTool; text: string; tip: string }[] = $derived([
    { id: 'Brush', text: 'MAP_MapInfo_Tool_Brush', tip: t('MAP_MapInfo_Tool_Brush_TT') },
    { id: 'Fill', text: 'MAP_MapInfo_Tool_Fill', tip: t('MAP_MapInfo_Tool_Fill_TT') },
    {
      id: 'Pick',
      text: 'MAP_MapInfo_Tool_Pick',
      tip: t('MAP_MapInfo_Tool_Pick_TT', mouseText('MapEditor_Map_Information_Pick')),
    },
  ])

  function pickLayer(layer: NonNullable<typeof info>['layers'][number]['layer']) {
    form.layer = layer
    // Another layer has other rows
    form.value = NONE
  }

  const save = () => saveWith(api.id, () => api.startTask('map/map-info/save').done)
  async function reload() {
    if (info?.unsaved) {
      const isSure = await confirm({
        title: t('MAP_MapInfo_Reload'),
        text: t('MAP_MapInfo_Reload_TT'),
        accept: t('MAP_MapInfo_Reload'),
        danger: true,
      })
      if (!isSure) return
    }
    const failure = await reading.run((options) => api.startTask('map/map-info/reload', null, options))
    if (failure) report(failure)
  }
</script>

<p>{t('MAP_MapInfo_Description')}</p>
{#if area === null}
  <p>{t('MAP_MapInfo_No_Area')}</p>
{:else if !info?.isOpen}
  <p role="status">{t('MAP_MapInfo_Loading')}</p>
{:else}
  <Section title={t('MAP_MapInfo_Status_Header')} tip={t('MAP_MapInfo_Status_Header_TT')}>
    <p>{t('MAP_MapInfo_Status_Tiles', info.tiles.length, area)}</p>
    {#if info.unsaved}<p class="unsaved">{t('MAP_MapInfo_Status_Modified', info.unsaved)}</p>{/if}
    {#if info.failed}<p class="warning">{t('MAP_MapInfo_Status_Load_Errors', info.failed)}</p>{/if}
    {const bad = $derived(info.tiles.filter((tile) => tile.hasErrors).length)}
    {#if bad}<p class="error">{t('MAP_MapInfo_Status_Bad_Slots', bad)}</p>{/if}
  </Section>

  <Section title={t('MAP_MapInfo_Layer_Header')} tip={t('MAP_MapInfo_Layer_Header_TT')}>
    <div role="radiogroup" aria-label={t('MAP_MapInfo_Layer_Header')}>
      {#each info.layers as known (known.layer)}
        <label class="choice" {@attach tooltip(t(`${known.title}_TT`, known.param))}>
          <input
            type="radio"
            name="{id}-layer"
            checked={form.layer === known.layer}
            onchange={() => pickLayer(known.layer)}
          />
          {t(known.title)}
        </label>
      {/each}
    </div>
  </Section>

  <Section title={t('MAP_MapInfo_Tool_Header')} tip={t('MAP_MapInfo_Tool_Header_TT')}>
    <div class="line" role="radiogroup" aria-label={t('MAP_MapInfo_Tool_Header')}>
      {#each tools as tool (tool.id)}
        <label class="choice" {@attach tooltip(tool.tip)}>
          <input type="radio" name="{id}-tool" checked={form.tool === tool.id} onchange={() => (form.tool = tool.id)} />
          {t(tool.text)}
        </label>
      {/each}
    </div>
    {#if form.tool === 'Brush'}
      <div {@attach tooltip(t('MAP_MapInfo_Brush_Size_TT'))}>
        <span class="muted">{t('MAP_MapInfo_Brush_Size_Format', size, size * 4)}</span>
        <RangeField
          bare
          live
          label={t('MAPWLD_Brush_Size')}
          value={size}
          range={{ min: 1, max: 64, perUnit: 1 }}
          onchange={(size) => settings.set({ MapInfo_BrushSize: size })}
        />
      </div>
    {/if}
  </Section>

  <Section title={t('MAP_MapInfo_Value_Header')} tip={t('MAP_MapInfo_Value_Header_TT', layer?.param ?? '')}>
    {#if palette && !palette.length}<p class="error">{t('MAP_MapInfo_No_Param', layer?.param ?? '')}</p>{/if}
    <div class="search">
      <SearchField
        value={search}
        {exact}
        label={t('MAPWLD_Search_Values')}
        onfilter={(text, isExact) => {
          search = text
          exact = isExact
        }}
      />
    </div>
    <div class="palette" role="listbox" aria-label={t('MAP_MapInfo_Value_Header')}>
      {#each [{ id: NONE, name: t('MAP_MapInfo_Value_None_Name'), color: undefined }, ...rows] as row (row.id)}
        <button type="button" role="option" aria-selected={form.value === row.id} onclick={() => (form.value = row.id)}>
          <span
            class={['swatch', { none: !row.color }]}
            style:background-color={row.color && `rgb(${row.color.join(' ')})`}
          ></span>
          {row.id}
          {row.name}
        </button>
      {/each}
    </div>
    <p>{t('MAP_MapInfo_Selected', chosenText)}</p>
    {#each chosen?.fields as field, index (index)}<p class="muted kit-selectable">{field}</p>{/each}
  </Section>

  <Section title={t('MAP_MapInfo_Display_Header')} tip={t('MAP_MapInfo_Display_Header_TT')}>
    <div {@attach tooltip(t('MAP_MapInfo_Opacity_TT'))}>
      <span class="muted">{t('MAPWLD_Opacity')}</span>
      <RangeField
        bare
        live
        label={t('MAPWLD_Opacity')}
        value={settings.values?.MapInfo_Opacity ?? 0.5}
        range={{ min: 0.05, max: 1, step: 0.05, perUnit: 100 }}
        onchange={(opacity) => settings.set({ MapInfo_Opacity: opacity })}
      />
    </div>
    <Checkbox
      checked={settings.values?.MapInfo_HighlightSelected ?? false}
      tip={t('MAP_MapInfo_Highlight_Selected_TT')}
      onchange={(checked) => settings.set({ MapInfo_HighlightSelected: checked })}
    >
      {t('MAP_MapInfo_Highlight_Selected')}
    </Checkbox>
    <Checkbox
      checked={settings.values?.MapInfo_ShowTileOutlines ?? false}
      tip={t('MAP_MapInfo_Show_Outlines_TT')}
      onchange={(checked) => settings.set({ MapInfo_ShowTileOutlines: checked })}
    >
      {t('MAP_MapInfo_Show_Outlines')}
    </Checkbox>
  </Section>

  <Section title={t('MAP_MapInfo_Actions_Header')} tip={t('MAP_MapInfo_Actions_Header_TT')}>
    <div class="line">
      <Button disabled={!info.unsaved} tip={t('MAP_MapInfo_Save_TT', keyText('Save') ?? '')} onclick={save}>
        {t('MAP_MapInfo_Save')}
      </Button>
      <Button disabled={!steps.value?.undo.length} tip={t('MAP_MapInfo_Undo_TT', keyText('Undo') ?? '')} onclick={undo}>
        {t('MAP_MapInfo_Undo')}
      </Button>
      <Button disabled={!steps.value?.redo.length} tip={t('MAP_MapInfo_Redo_TT', keyText('Redo') ?? '')} onclick={redo}>
        {t('MAP_MapInfo_Redo')}
      </Button>
      <Button disabled={reading.running} tip={t('MAP_MapInfo_Reload_TT')} onclick={reload}>
        {t('MAP_MapInfo_Reload')}
      </Button>
    </div>
    {#if reading.running}<Progress value={null} label={t('MAP_MapInfo_Loading')} />{/if}
  </Section>
{/if}

<style>
  p {
    margin: 0;
  }

  .muted {
    color: var(--kit-muted);
  }

  .unsaved,
  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .error {
    color: var(--ImGui_Invalid_Text_Color);
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem 0.8rem;
  }

  .choice {
    display: flex;
    gap: 0.4rem;
    align-items: center;
  }

  .search {
    display: flex;
    flex: none;
  }

  .palette {
    overflow: auto;
    height: 14rem;
    border: 1px solid var(--kit-line);
  }

  .palette button {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    width: 100%;
    padding: 0.1rem 0.4rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
  }

  .palette button:hover {
    background: var(--ImGui_Selection_Hover);
  }

  .palette button[aria-selected='true'] {
    background: var(--ImGui_Selection);
  }

  .swatch {
    flex: none;
    width: 0.9rem;
    height: 0.9rem;
    border: 1px solid var(--kit-line);
  }

  .none {
    background: repeating-conic-gradient(#3a3a3a 0% 25%, #888 0% 50%) 0 0 / 0.5rem 0.5rem;
  }
</style>
