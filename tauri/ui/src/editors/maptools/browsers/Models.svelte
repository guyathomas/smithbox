<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Combo, ErrorPanel, Select, t } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import Browser from '$lib/preview/Browser.svelte'
  import type { ModelChoice } from '../../../bindings/ed-preview/browser'
  import type { Category, Stamp } from '../../../bindings/ed-maptools/browsers'
  import PortDialog from '../../map/asset-transfer/PortDialog.svelte'
  import { run } from '../../map/ui/shared.svelte'
  import Toggle from '../transform/Toggle.svelte'
  import Variant from '../variant/Variant.svelte'
  import CollisionBrowser from './CollisionBrowser.svelte'
  import { browser, label } from './shared'

  const { api, view, shared, outdated } = browser()
  const config = liveSettings()
  const page = resource(() => api.call('map/browser/models', view.view), {
    outdated: (e) => outdated(e) || (e.kind === 'files-changed' && e.project === api.id),
  })
  const opened = resource(
    () => api.call('map/transfer/parts', { view: view.view, source: null, filter: '', start: 0, count: 0 }),
    { outdated },
  )
  const variants = resource(() => api.call('map/variant/supported'))
  const files = resource(() => api.call('map/transfer/files'))
  let chosen = $state<Category>('Character')
  let origin = $state('')
  let selected = $state.raw<ModelChoice>()
  let transfer = $state.raw<{ folder: string; piece: string; map: string; selection: Stamp }>()
  let variant = $state('')
  let status = $state('')
  let busy = $state(false)
  let placement = $state<{ object: number; after: number; view: number }>()
  const data = $derived(page.value)
  const target = $derived(data?.stamp.target)
  const category = $derived(data?.categories.includes(chosen) ? chosen : data?.categories[0])
  const showOther = $derived(
    category === 'MapPiece' &&
      !data?.create &&
      files.value?.pieces &&
      config.value?.MapEditor_Model_Selector_Show_Other_Maps,
  )
  const folders = resource(() => (showOther ? api.call('map/browser/piece-folders') : Promise.resolve([])), {
    outdated: (event) => event.kind === 'previews-changed' && event.project === api.id,
  })
  const home = $derived(data?.folder ?? data?.map)
  const source = $derived(showOther && folders.value?.some((item) => item.map === origin) ? origin : home)
  const foreign = $derived(showOther && source?.toLowerCase() !== home?.toLowerCase())
  const prompt = $derived(foreign && config.value?.MapEditor_Model_Selector_Prompt_Map_Piece_Port)
  const choices = $derived.by(() => {
    const result = (folders.value ?? []).map((item) => ({
      value: item.map,
      label: item.alias ? item.map + ' · ' + item.alias : item.map,
    }))
    if (!home) return result
    // Always offer the selection's own folder first, even if it has no model files yet.
    const key = home.toLowerCase()
    const here = result.find((item) => item.value.toLowerCase() === key)
    return [
      { value: home, label: t('MAP_MapPiecePort_Source_Own', here?.label ?? home) },
      ...result.filter((item) => item.value.toLowerCase() !== key),
    ]
  })

  $effect(() => {
    void target
    void category
    status = ''
    selected = undefined
    origin = ''
  })

  // A placed part gets its bounds on the next completed scene sync. Leave
  // the selection untouched so the next double-click can place another one.
  $effect(() => {
    if (!placement || placement.view !== view.view || (shared.sceneRevision[view.view] ?? 0) <= placement.after) return
    const { object, view: owner } = placement
    placement = undefined
    run(api.call('map/properties/frame', { view: owner, object }))
  })

  async function apply(id: string) {
    if (!data || !category || busy) return
    const { stamp, map } = data
    const after = shared.sceneRevision[view.view] ?? 0
    busy = true
    try {
      const changed = await api.call('map/browser/choose', {
        stamp,
        category,
        id,
        source: category === 'MapPiece' ? (source ?? null) : null,
      })
      if (changed.created !== null) {
        placement = { object: changed.created, after, view: stamp.view }
        status = label('Created', changed.model, map)
      } else
        status = changed.changed ? label('Changed', changed.changed, changed.model) : label('NoChange', changed.model)
    } finally {
      busy = false
      page.refresh()
    }
  }
  async function activate(model: ModelChoice) {
    selected = model
    if (prompt) {
      if (!data || !source || page.loading || transfer) return
      transfer = { folder: model.assetMapId ?? source, piece: model.id, map: data.map, selection: data.stamp }
    } else await apply(model.id)
  }
  function make(model: ModelChoice) {
    variant = model.modelName
  }
</script>

<div class="tool">
  {#if variant}
    <div>
      <Button
        onclick={() => {
          variant = ''
          page.refresh()
        }}
      >
        {label('Back')}
      </Button>
    </div>
    <Variant asset={variant} editor="map" view={view.view} makeNow />
  {:else if page.error}
    <ErrorPanel error={page.error} compact onretry={page.refresh} />
  {:else if !data}
    {#if !page.loading}<span>{label('NoMap')}</span>{/if}
  {:else}
    {#if data.create && (opened.value?.maps.length ?? 0) > 1}
      <Combo
        label={label('Target')}
        value={data.map}
        options={(opened.value?.maps ?? []).map((m) => ({ value: m.name, label: m.name }))}
        onselect={(map) => run(api.call('map/pick', { view: view.view, map }))}
      />
    {:else}
      <strong>{data.map}</strong>
    {/if}
    <details>
      <summary>{label('ModelOptions')}</summary>
      <div class="options">
        <Toggle {config} field="MapEditor_Model_Selector_Load_Textures_On_Create" label={label('Textures')} />
        <Toggle {config} field="MapEditor_Model_Selector_Update_Name" label={label('Names')} />
        {#if data.update_number}
          <Toggle {config} field="MapEditor_Model_Selector_Update_Instance_ID" label={label('Numbers')} />
        {/if}
        <Toggle {config} field="MapEditor_Model_Selector_Display_Aliases" label={label('Aliases')} />
        <Toggle {config} field="MapEditor_Model_Selector_Display_Tags" label={label('Tags')} />
        <Toggle {config} field="MapEditor_Model_Selector_Display_Low_Detail_Entries" label={label('Low')} />
        {#if files.value?.pieces}
          <Toggle
            {config}
            field="MapEditor_Model_Selector_Show_Other_Maps"
            label={t('MAP_MapPiecePort_Option_Show_Other_Maps')}
          />
          {#if config.value?.MapEditor_Model_Selector_Show_Other_Maps}
            <Toggle
              {config}
              field="MapEditor_Model_Selector_Prompt_Map_Piece_Port"
              label={t('MAP_MapPiecePort_Option_Prompt')}
            />
            {#if files.value.textures && config.value?.MapEditor_Model_Selector_Prompt_Map_Piece_Port}
              <Toggle
                {config}
                field="MapEditor_Model_Selector_Port_Textures"
                label={t('MAP_MapPiecePort_Option_Textures')}
              />
            {/if}
          {/if}
        {/if}
      </div>
    </details>
    {#if category}
      <span>{data.create ? label('CreateHelp', data.map) : label('SwitchHelp', data.matching.length)}</span>
      {#if data.create}
        <Select
          label={label('Category')}
          value={category}
          options={data.categories.map((value) => ({ value, label: label(value) }))}
          onselect={(value) => (chosen = value as Category)}
        />
      {/if}
      {#if showOther}
        {#if folders.error}<ErrorPanel compact error={folders.error} onretry={folders.refresh} />{/if}
        <Combo value={source ?? ''} label={t('PREVIEW_Browser_Map')} options={choices} onselect={(v) => (origin = v)} />
        {#if foreign}
          <span>{t(prompt ? 'MAP_MapPiecePort_Source_Other' : 'MAP_MapPiecePort_Source_Other_Swap', data.map)}</span>
        {/if}
      {/if}
      {#if category === 'Asset' && variants.value && selected}
        <Button onclick={() => selected && make(selected)}>{label('MakeVariant')}</Button>
      {/if}
      {#if status}<span role="status">{status}</span>{/if}
      {#if category === 'Collision'}
        <CollisionBrowser items={data.collisions} apply={(id) => run(apply(id))} />
      {:else}
        <div class="body" aria-busy={busy}>
          {#key category}
            <Browser
              kind={category}
              map={category === 'MapPiece' ? source : undefined}
              mapEditor
              onchange={(item) => (selected = item)}
              onactivate={activate}
              onarrow={!data.create && !prompt ? activate : undefined}
              onvariant={category === 'Asset' && variants.value ? make : undefined}
            />
          {/key}
        </div>
      {/if}
    {:else}
      <span>{label('Unsupported')}</span>
    {/if}
  {/if}
</div>

{#if transfer}
  <PortDialog
    {...transfer}
    copyTextures={config.value?.MapEditor_Model_Selector_Port_Textures}
    ondone={(report) => {
      status = [report.text, ...report.problems].join('\n')
      files.refresh()
      folders.refresh()
    }}
    onclose={() => {
      transfer = undefined
      page.refresh()
    }}
  />
{/if}

<style>
  .tool,
  .options {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
  .tool {
    box-sizing: border-box;
    height: 100%;
    padding: 0.45rem;
    overflow: auto;
    overflow-wrap: anywhere;
  }
  .options {
    padding: 0.5rem 0.25rem;
  }
  .body {
    flex: 1;
    min-height: 14rem;
  }
  summary {
    cursor: pointer;
  }
</style>
