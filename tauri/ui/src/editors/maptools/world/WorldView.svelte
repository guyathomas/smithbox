<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, Combo, ErrorPanel, Section, Select, t } from '$lib/kit'
  import { defineShortcuts, settingsOf } from '$lib/shell'
  import type { WorldGame, Layer, Stroke, TileInfo } from '../../../bindings/ed-maptools/world'
  import { useMaps, isOf, run } from '../../map/ui/shared.svelte'
  import { confirm } from '../lists/actions'
  import { lookup, tileRect, slot, type Point, type Tool } from './geometry'
  import Canvas from './Canvas.svelte'
  import Palette from './Palette.svelte'
  import { stateOf } from './state.svelte'

  let { game }: { game: WorldGame } = $props()
  const { api, view } = useMaps()
  const remembered = stateOf(api.id, view.view)
  const l = (key: string, ...args: unknown[]) => t('MAP_MapInfo_' + key, ...args)
  const text = (key: string, ...args: unknown[]) => t('MAP_World_' + key, ...args)
  const sizes = ['Small', 'Medium', 'Large'] as const
  const layers: Layer[] = ['MapPiece', 'MapName', 'Weather', 'Mimicry']
  const modes: Tool[] = ['Brush', 'Fill', 'Pick']
  const prefs = settingsOf([
    'MapInfo_BrushSize',
    'MapInfo_Opacity',
    'MapInfo_HighlightSelected',
    'MapInfo_ShowTileOutlines',
    'WorldMapDisplayTiles',
    'WorldMapDisplaySmallTiles',
    'WorldMapDisplayMediumTiles',
    'WorldMapDisplayLargeTiles',
    'WorldMapLockMovement',
    'WorldMapFilter_IncludeSmallTiles',
    'WorldMapFilter_IncludeMediumTiles',
    'WorldMapFilter_IncludeLargeTiles',
    'WorldMapFilter_RestrictBySource',
    'WorldMapDisplayUnderground',
  ])
  const settings = $derived(prefs.values)
  const sheet = resource(() => api.startTask('map/world/open').done)
  const blocks = resource(() => api.call('map/world/blocks'))
  const sources = $derived(
    (game === 'ER'
      ? ['Lands_Between', 'SotE']
      : [
          'Limveld',
          'Limveld_Mountaintops',
          'Limveld_Crater',
          'Limveld_Rotted_Woods',
          'Forsaken_Hollows',
          'Limveld_Noklateo',
        ]
    ).map((name, i) => ({ label: l('Source_' + name), value: i === 1 && game === 'ER' ? 'M10' : 'M0' + i })),
  )
  let source = $state(remembered.source)
  const area = $derived(source === 'M10' ? 61 : 60)
  const underground = $derived(game === 'NR' && sheet.value?.cells.some((c) => c.map === source + '_B1'))
  const map = $derived(underground && settings.WorldMapDisplayUnderground ? source + '_B1' : source)
  const maps = resource(() => api.call('map/maps', { view: view.view }), { outdated: (e) => isOf(e, api.id) })
  const loaded = $derived(new Set(maps.value?.filter((m) => m.state !== 'Closed').map((m) => m.name)))
  const shown = $derived(
    sizes.map((s, i) => !!settings.WorldMapDisplayTiles && (settings[`WorldMapDisplay${s}Tiles`] ?? i === 0)),
  )
  const filtered = $derived(
    (blocks.value ?? []).filter(
      (b) =>
        b.area === area &&
        (game === 'ER' || !settings.WorldMapFilter_RestrictBySource || b.variant === Number(source.slice(1))) &&
        (settings[`WorldMapFilter_Include${sizes[b.level]!}Tiles`] ?? true),
    ),
  )
  let canvas = $state<ReturnType<typeof Canvas>>()
  let editing = $state(remembered.editing)
  let selected = $state<string[]>(remembered.selected)
  let hover = $state.raw<{ tile: TileInfo; pixel: Point; value: number | undefined }>()
  let focused = $state<number | undefined>(remembered.focused)
  let busy = $state(false)
  let message = $state('')
  let value = $state(remembered.value)
  let layer = $state<Layer>(remembered.layer)
  let tool = $state<Tool>(remembered.tool)
  $effect(() => {
    Object.assign(remembered, { source, editing, selected, focused, value, layer, tool })
  })
  const info = resource(
    async () => {
      if (!editing) return null
      await api.startTask('map/world/load').done
      return api.call('map/world/info')
    },
    { outdated: (e) => (e.kind === 'doc-changed' || e.kind === 'files-changed') && e.project === api.id },
  )
  const data = $derived(info.value)
  const tiles = $derived(data?.tiles.filter((t) => t.area === area) ?? [])
  const tile = $derived(tiles.find((t) => t.doc === focused) ?? tiles.find((t) => t.dirty) ?? tiles[0])
  const modified = $derived(data?.tiles.filter((t) => t.dirty) ?? [])
  const palette = resource(
    async () => (editing ? { area, layer, data: await api.call('map/world/palette', { area, layer }) } : null),
    {
      outdated: (e) => e.kind === 'doc-changed' && e.project === api.id,
    },
  )
  // A refreshed palette can arrive after a layer switch. Only offer values for the active layer.
  const activePalette = $derived(
    palette.value?.area === area && palette.value.layer === layer ? palette.value.data : undefined,
  )
  const colors = $derived(
    lookup(activePalette, settings.MapInfo_Opacity ?? 0.6, !!settings.MapInfo_HighlightSelected, value),
  )
  const overlay = $derived(
    editing
      ? {
          layer,
          value,
          tool,
          size: settings.MapInfo_BrushSize ?? 4,
          colors,
          outlines: settings.MapInfo_ShowTileOutlines ?? true,
          tiles,
        }
      : undefined,
  )
  const names = $derived(selected.filter((name) => filtered.some((b) => b.name === name)))
  const canEdit = $derived(editing && !!data?.revision && !busy && !info.loading)
  const missing = $derived(tiles.filter((t) => t.errors.some(Boolean)))

  function changeLayer(next: string) {
    if (next === layer) return
    layer = next as Layer
    value = 255
  }
  function changeSource(v: string) {
    source = v
    selected = []
    focused = undefined
    canvas?.reset()
  }

  async function edit(work: (revision: NonNullable<Stroke['revision']>) => Promise<unknown>) {
    const revision = data?.revision
    if (!canEdit || !revision) return
    busy = true
    message = ''
    try {
      await work(revision)
    } finally {
      busy = false
      info.refresh()
    }
  }
  function paint(action: Stroke['tool']) {
    if (hover) focused = hover.tile.doc
    run(edit((revision) => api.startTask('map/world/paint', { revision, area, layer, value, tool: action }).done))
  }
  function history(redo: boolean) {
    run(edit((revision) => api.call('map/world/history', { revision, redo })))
  }
  function save(doc: number | null) {
    run(
      edit(async (revision) => {
        const report = await api.startTask('map/world/save', { revision, doc }).done
        message = [
          text('Saved', report.saved.length),
          ...report.warnings,
          ...report.failed.map((f) => f.error.message),
        ].join('\n')
      }),
    )
  }
  function reload(t: TileInfo) {
    run(
      edit(async (revision) => {
        if (await confirm(l('Reload'), text('Revert', t.name)))
          await api.startTask('map/world/revert', { revision, doc: t.doc }).done
      }),
    )
  }
  function reloadAll() {
    run(
      edit(async (revision) => {
        if (await confirm(t('MAPWLD_Reload_All'), t('MAPWLD_Reload_All_Confirm', modified.length))) {
          await api.startTask('map/world/reload', revision).done
        }
      }),
    )
  }
  defineShortcuts([
    { id: 'MapEditor_Reset_World_Map_Zoom_Level', context: 'map/world', run: () => canvas?.reset() },
    { id: 'Undo', context: 'map/world', run: () => (editing ? history(false) : false) },
    { id: 'Redo', context: 'map/world', run: () => (editing ? history(true) : false) },
    { id: 'Save', context: 'map/world', run: () => (editing ? save(null) : false) },
  ])
</script>

<div class="view">
  <div class="bar">
    <Select label={l('Map_Source')} options={sources} value={source} disabled={busy} onselect={changeSource} />
    {#if game === 'ER'}
      <Button primary={!editing} disabled={busy} onclick={() => (editing = false)}>{l('Mode_World_Map')}</Button>
      <Button primary={editing} disabled={busy} onclick={() => (editing = true)}>{l('Mode_Editor')}</Button>
    {:else if underground}
      <Checkbox
        checked={!!settings.WorldMapDisplayUnderground}
        onchange={(v) => prefs.set({ WorldMapDisplayUnderground: v })}
      >
        {l('Display_Underground')}
      </Checkbox>
    {/if}
    <Button onclick={() => canvas?.reset()}>{text('Reset')}</Button>
  </div>
  <div class="workspace">
    <Canvas
      bind:this={canvas}
      bind:zoom={remembered.zoom}
      bind:pan={remembered.pan}
      sheet={sheet.value}
      fallbackSize={game === 'NR' ? 6 * 256 : 41 * 256}
      {map}
      blocks={filtered}
      {selected}
      {shown}
      {loaded}
      {overlay}
      locked={!!settings.WorldMapLockMovement}
      busy={busy || info.loading}
      select={(v) => (selected = v)}
      pick={(v) => (value = v)}
      {paint}
      bind:hover
    />
    <aside>
      {#if sheet.error}<p class="hint">{text('Unavailable')}</p>
        <ErrorPanel error={sheet.error} onretry={sheet.refresh} />{/if}
      {#if blocks.error}<ErrorPanel error={blocks.error} onretry={blocks.refresh} />{/if}
      {#if maps.error}<ErrorPanel error={maps.error} onretry={maps.refresh} />{/if}
      <Checkbox checked={!!settings.WorldMapLockMovement} onchange={(v) => prefs.set({ WorldMapLockMovement: v })}>
        {text('Lock')}
      </Checkbox>
      {#if !editing}
        <p>{text('BrowseHelp')}</p>
        <Section title={l('Tile_Display_Header')}>
          <Checkbox checked={!!settings.WorldMapDisplayTiles} onchange={(v) => prefs.set({ WorldMapDisplayTiles: v })}>
            {l('Display_Tiles')}
          </Checkbox>
          {#each sizes as size, i (size)}
            <Checkbox
              checked={settings[`WorldMapDisplay${size}Tiles`] ?? i === 0}
              disabled={!settings.WorldMapDisplayTiles}
              onchange={(v) => prefs.set({ [`WorldMapDisplay${size}Tiles`]: v })}
            >
              {l('Display_' + size)}
            </Checkbox>
          {/each}
        </Section>
        <Section title={text('Filter')}>
          {#if game === 'NR'}
            <Checkbox
              checked={!!settings.WorldMapFilter_RestrictBySource}
              onchange={(v) => prefs.set({ WorldMapFilter_RestrictBySource: v })}
            >
              {l('Filter_Restrict')}
            </Checkbox>
          {/if}
          {#each sizes as size (size)}
            <Checkbox
              checked={settings[`WorldMapFilter_Include${size}Tiles`] ?? true}
              onchange={(v) => prefs.set({ [`WorldMapFilter_Include${size}Tiles`]: v })}
            >
              {text(size)}
            </Checkbox>
          {/each}
        </Section>
        <Section title={l('Selected_Tiles_Header')}>
          {#each names as name (name)}
            <div class="bar">
              <code>{name}</code>
              <Button
                disabled={loaded.has(name)}
                onclick={() => run(api.call('map/load', { view: view.view, map: name, select: true, atOnce: false }))}
              >
                {l(loaded.has(name) ? 'Selected_Tiles_Loaded' : 'Selected_Tiles_Load')}
              </Button>
            </div>
            <small>{maps.value?.find((m) => m.name === name)?.alias ?? ''}</small>
          {:else}
            <p>{text('PickMap')}</p>
          {/each}
          {#if names.filter((n) => !loaded.has(n)).length > 1}
            <Button
              onclick={() =>
                run(
                  api.call('map/load-all', {
                    view: view.view,
                    maps: names.filter((n) => !loaded.has(n)),
                    preferred: null,
                  }),
                )}
            >
              {text('LoadSelected')}
            </Button>
          {/if}
        </Section>
        {#if filtered.length}
          <Combo
            label={text('Find')}
            options={filtered.map((b) => ({ label: [b.name, b.alias].filter(Boolean).join(' · '), value: b.name }))}
            value={names[0] ?? ''}
            onselect={(name) => {
              const block = filtered.find((b) => b.name === name)
              if (block) {
                selected = [name]
                canvas?.focus(block)
              }
            }}
          />
        {/if}
      {:else}
        {#if info.error}<ErrorPanel error={info.error} onretry={info.refresh} />
        {:else if data}
          <Section title={l('Actions_Header')}>
            <div class="bar">
              <Button disabled={!canEdit || !data.undo} onclick={() => history(false)}>{l('Undo')}</Button>
              <Button disabled={!canEdit || !data.redo} onclick={() => history(true)}>{l('Redo')}</Button>
              <Button primary disabled={!canEdit || !modified.length} onclick={() => save(null)}>
                {text('SaveAll', modified.length)}
              </Button>
              <Button disabled={!canEdit} onclick={reloadAll}>{t('MAPWLD_Reload_All')}</Button>
            </div>
            {#if message}<p role="status">{message}</p>{/if}
            <small>{l('Status_Tiles', tiles.length, 'm' + area)}</small>
            {#if modified.length}<p>{l('Status_Modified', modified.length)}</p>{/if}
            {#if data.errors.length}
              <details>
                <summary>{l('Status_Load_Errors', data.errors.length)}</summary>
                {#each data.errors as error (error)}<p>{error}</p>{/each}
              </details>
            {/if}
            {#if missing.length}<p class="hint">{l('Status_Bad_Slots', missing.length)}</p>{/if}
            {#if tile}
              <Combo
                label={text('Tile')}
                value={String(tile.doc)}
                options={tiles.map((t) => ({ value: String(t.doc), label: t.name + (t.dirty ? ' *' : '') }))}
                onselect={(id) => {
                  focused = Number(id)
                  const chosen = tiles.find((t) => t.doc === focused)
                  if (chosen) canvas?.focus(tileRect(chosen))
                }}
              />
              <div class="bar">
                <Button onclick={() => canvas?.focus(tileRect(tile!))}>{text('Locate')}</Button>
                <Button disabled={!canEdit || !tile.dirty} onclick={() => save(tile!.doc)}>{l('Save')}</Button>
                <Button disabled={!canEdit} onclick={() => reload(tile!)}>{l('Reload')}</Button>
              </div>
              {#if tile.errors[slot(layer)]}<small>{t(tile.errors[slot(layer)]!)}</small>{/if}
            {/if}
          </Section>
          <Section title={l('Layer_Header')}>
            <Select
              label={l('Layer_Header')}
              options={layers.map((s) => ({ value: s, label: l('Layer_' + s) }))}
              value={layer}
              onselect={changeLayer}
            />
            <div class="bar">
              {#each modes as mode (mode)}
                <Button primary={tool === mode} onclick={() => (tool = mode)}>{l('Tool_' + mode)}</Button>
              {/each}
            </div>
            {#if tool === 'Brush'}
              <label>
                {l('Brush_Size_Format', overlay?.size ?? 4, (overlay?.size ?? 4) * 4)}
                <input
                  type="range"
                  min="1"
                  max="64"
                  value={overlay?.size ?? 4}
                  oninput={(e) => prefs.set({ MapInfo_BrushSize: e.currentTarget.valueAsNumber })}
                />
              </label>
            {/if}
            <small>{text('PaintHelp')}</small>
          </Section>
          <Section title={l('Display_Header')}>
            <label>
              {text('Opacity', Math.round(100 * (settings.MapInfo_Opacity ?? 0.6)))}
              <input
                type="range"
                min=".05"
                max="1"
                step=".01"
                value={settings.MapInfo_Opacity ?? 0.6}
                oninput={(e) => prefs.set({ MapInfo_Opacity: e.currentTarget.valueAsNumber })}
              />
            </label>
            <Checkbox
              checked={!!settings.MapInfo_HighlightSelected}
              onchange={(v) => prefs.set({ MapInfo_HighlightSelected: v })}
            >
              {l('Highlight_Selected')}
            </Checkbox>
            <Checkbox
              checked={settings.MapInfo_ShowTileOutlines ?? true}
              onchange={(v) => prefs.set({ MapInfo_ShowTileOutlines: v })}
            >
              {l('Show_Outlines')}
            </Checkbox>
          </Section>
          {#if palette.error}<ErrorPanel error={palette.error} onretry={palette.refresh} />
          {:else if activePalette}<Palette {area} {layer} data={activePalette} bind:value sampled={hover?.value} />{/if}
        {:else}<p>{l('Loading')}</p>{/if}
      {/if}
    </aside>
  </div>
</div>

<style>
  .view {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    overflow: hidden;
    container-type: inline-size;
  }
  .workspace {
    min-height: 0;
    flex: 1;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(15rem, 24%);
  }
  .bar {
    display: flex;
    gap: 4px;
    flex-wrap: wrap;
    align-items: center;
    padding: 3px;
  }
  aside {
    padding: 5px;
    overflow: auto;
    min-width: 0;
    border-left: 1px solid var(--kit-line);
  }
  code {
    margin-right: auto;
  }
  small,
  p {
    display: block;
    white-space: pre-line;
    overflow-wrap: anywhere;
    color: var(--kit-muted);
    margin: 4px 0;
  }
  input[type='range'] {
    width: 100%;
    display: block;
  }
  .hint {
    color: #d8ab61;
  }
  @container (max-width:34rem) {
    .workspace {
      grid-template-columns: 1fr;
      grid-template-rows: minmax(12rem, 55%) minmax(0, 1fr);
    }
  }
</style>
