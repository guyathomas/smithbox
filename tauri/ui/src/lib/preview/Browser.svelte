<!-- A single click chooses a model. A double click or Enter invokes the host editor's action. -->
<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { ApiError, onEvent, onMissedEvents, useProject } from '$lib/api'
  import { Button, Combo, EmptyState, ErrorPanel, RangeField, Rows, SearchField, t, tooltip } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import type { ModelChoice, ModelMap, ModelPreviewKind } from '../../bindings/ed-preview/browser'
  import type { ModelPreviewEntry } from '../../bindings/sb-render/viewport_ui'
  import { nearby, Thumbnails } from './thumbnails'

  interface Props {
    kind: ModelPreviewKind
    map?: string
    /** Keep the folder selector visible when the host owns the map selection. */
    onmapchange?: (map: string) => void
    selected?: string
    mapEditor?: boolean
    onarrow?: (entry: ModelChoice) => unknown
    onvariant?: (entry: ModelChoice) => void
    onchange?: (entry: ModelChoice) => unknown
    onactivate: (entry: ModelChoice) => unknown
  }

  let {
    kind,
    map,
    onmapchange,
    selected,
    mapEditor = false,
    onchange,
    onactivate,
    onarrow,
    onvariant,
  }: Props = $props()
  const api = useProject()
  const settings = liveSettings()
  let maps = $state.raw<ModelMap[]>([])
  let ownMap = $state<string>()
  const selectMap = $derived(kind === 'MapPiece' && (map === undefined || !!onmapchange))
  const folder = $derived(kind === 'MapPiece' ? (map ?? ownMap ?? maps[0]?.map) : undefined)
  let chosen = $derived.by(() => {
    // The same stem can belong to two different map folders.
    void folder
    return selected
  })
  let mapError = $state.raw<ApiError>()
  let listError = $state.raw<ApiError>()
  let actionError = $state.raw<ApiError>()
  let thumbnailError = $state.raw<ApiError>()
  let items = $state.raw<ModelChoice[]>()
  let search = $state('')
  let exact = $state(false)
  let generation = $state(0)
  let width = $state(0)
  let rows = $state<Rows>()
  let grid = $state<HTMLDivElement>()
  let first = $state(0)
  let last = $state(0)
  const preview = $derived(
    (mapEditor
      ? settings.value?.MapEditor_Model_Selector_Use_Previews
      : settings.value?.Interface_Asset_Browser_Use_Previews) ?? false,
  )
  const hideLow = $derived(mapEditor && !settings.value?.MapEditor_Model_Selector_Display_Low_Detail_Entries)
  const aliases = $derived(!mapEditor || (settings.value?.MapEditor_Model_Selector_Display_Aliases ?? true))
  const tags = $derived(mapEditor && settings.value?.MapEditor_Model_Selector_Display_Tags)
  const size = $derived(Math.min(512, Math.max(64, settings.value?.Interface_Model_Preview_Size ?? 128)) / 14)
  const columns = $derived(
    preview
      ? Math.max(
          1,
          Math.floor(
            (width / (parseFloat(getComputedStyle(document.documentElement).fontSize) || 14) - 1 + 0.5) / (size + 0.5),
          ),
        )
      : 1,
  )
  const count = $derived(Math.ceil((items?.length ?? 0) / columns))
  const previews = $derived.by(() => {
    void generation
    return new Thumbnails(
      (entry) => api.startTask('viewport/model-thumbnail', entry),
      (error) => (thumbnailError = error),
    )
  })

  // Clearing the renderer cache affects every browser of this project, including ones
  // with unavailable entries. The same event updates the caller and the other browsers.
  $effect(() =>
    onEvent('previews-changed', ({ project }) => {
      if (project === api.id) generation++
    }),
  )
  $effect(() => onMissedEvents(() => generation++))
  $effect(() => {
    const images = previews
    thumbnailError = undefined
    return () => images.dispose()
  })
  $effect(() => {
    void generation
    if (!selectMap) return
    let disposed = false
    void api.call('preview/browser/maps').then(
      (result) => {
        if (!disposed) {
          maps = result
          mapError = undefined
          if (map === undefined && result[0]) onmapchange?.(result[0].map)
        }
      },
      (error) => {
        if (!disposed) mapError = ApiError.from(error)
      },
    )
    return () => {
      disposed = true
    }
  })
  $effect(() => {
    void generation
    listError = undefined
    actionError = undefined
    items = undefined
    if (kind === 'MapPiece' && !folder) {
      items = []
      return
    }
    const omitLow = hideLow
    const task = api.startTask('preview/browser/models', { kind, map: folder ?? null, filter: search, exact })
    let disposed = false
    let done = false
    void task.done.then(
      (result) => {
        done = true
        if (!disposed) items = omitLow ? result.filter((item) => !item.id.toLowerCase().endsWith('_l')) : result
      },
      (error) => {
        done = true
        if (!disposed) listError = ApiError.from(error)
      },
    )
    return () => {
      disposed = true
      if (!done) void task.cancel().catch(() => {})
    }
  })

  function entry(item: ModelChoice): ModelPreviewEntry {
    return { id: item.id, kind, mapId: item.assetMapId }
  }
  $effect(() => {
    const visible = preview && items ? nearby(items, first * columns, last * columns).map(entry) : []
    const queue = previews
    untrack(() => queue.show(visible))
  })

  async function refresh() {
    try {
      await api.call('viewport/clear-thumbnails')
    } catch (reason) {
      actionError = ApiError.from(reason)
    }
  }
  async function choose(item: ModelChoice, activate = false, arrow = false) {
    chosen = item.id
    actionError = undefined
    try {
      if (activate) await onactivate(item)
      else {
        await onchange?.(item)
        if (arrow) await onarrow?.(item)
      }
    } catch (reason) {
      actionError = ApiError.from(reason)
    }
  }

  async function navigate(event: KeyboardEvent, index: number) {
    if (!items || !rows) return
    let next = index
    switch (event.key) {
      case 'ArrowLeft':
        next--
        break
      case 'ArrowRight':
        next++
        break
      case 'ArrowDown':
        next += columns
        break
      case 'ArrowUp':
        next -= columns
        break
      case 'PageDown':
        next += rows.pageSize() * columns
        break
      case 'PageUp':
        next -= rows.pageSize() * columns
        break
      case 'Home':
        next = 0
        break
      case 'End':
        next = items.length - 1
        break
      case 'Enter': {
        event.preventDefault()
        const at = items[index]
        if (at) void choose(at, true)
        return
      }
      default:
        return
    }
    event.preventDefault()
    next = Math.min(items.length - 1, Math.max(0, next))
    const item = items[next]
    if (!item) return
    void choose(item, false, true)
    rows.scrollTo(Math.floor(next / columns))
    await tick()
    grid?.querySelector<HTMLButtonElement>('[data-cell="' + next + '"]')?.focus()
  }
</script>

<div class="browser">
  {#if selectMap}
    <Combo
      value={folder ?? ''}
      label={t('PREVIEW_Browser_Map')}
      options={maps.map((item) => ({ value: item.map, label: item.alias ? item.map + ' · ' + item.alias : item.map }))}
      onselect={(id) => (onmapchange ? onmapchange(id) : (ownMap = id))}
    />
  {/if}
  <div class="controls">
    {#each [false, true] as useGrid (useGrid)}
      {const mode = $derived(useGrid ? 'EDITOR_ModelPreview_Preview_Mode' : 'EDITOR_ModelPreview_List_Mode')}
      <Button
        aria-pressed={preview === useGrid}
        tip={t(mode + '_TT')}
        onclick={() =>
          settings.change(
            mapEditor
              ? { MapEditor_Model_Selector_Use_Previews: useGrid }
              : { Interface_Asset_Browser_Use_Previews: useGrid },
          )}
      >
        {t(mode)}
      </Button>
    {/each}
    {#if preview}
      <span class="size" {@attach tooltip(t('EDITOR_ModelPreview_Size_TT'))}>
        <RangeField
          value={Math.round(size * 14)}
          range={{ min: 64, max: 512, step: 1 }}
          label={t('EDITOR_ModelPreview_Size')}
          bare
          onchange={(value) => settings.change({ Interface_Model_Preview_Size: Math.round(value) })}
        />
      </span>
    {/if}
    <Button onclick={refresh} tip={t('EDITOR_ModelPreview_Refresh_TT')}>{t('EDITOR_ModelPreview_Refresh')}</Button>
  </div>
  <div class="controls">
    <SearchField
      value={search}
      {exact}
      onfilter={(value, whole) => {
        search = value
        exact = whole
      }}
    />
  </div>
  {#if actionError}<ErrorPanel compact error={actionError} />{/if}
  {#if preview && thumbnailError}
    <ErrorPanel compact error={thumbnailError} onretry={() => previews.retry()} />
  {/if}
  {#if mapError || listError}
    <ErrorPanel error={mapError ?? listError!} onretry={() => generation++} />
  {:else if !items}
    <EmptyState title={t('PREVIEW_Browser_Loading')} />
  {:else if !items.length}
    <EmptyState title={t('PREVIEW_Browser_Empty')} />
  {:else}
    <div class="grid" bind:this={grid} bind:clientWidth={width}>
      <Rows
        bind:this={rows}
        {count}
        rowHeight={preview ? size + 2.2 : 1.65}
        onrange={(from, to) => {
          first = from
          last = to
        }}
      >
        {#snippet row(i)}
          <div class="line">
            {#each items?.slice(i * columns, (i + 1) * columns) ?? [] as item, j (item.id)}
              {const index = $derived(i * columns + j)}
              {const url = $derived(preview ? previews.get(entry(item)) : undefined)}
              {const reason = $derived(url === null ? previews.reason(entry(item)) : undefined)}
              <button
                class={['model', { preview }]}
                aria-pressed={chosen === item.id}
                style:--size={size + 'rem'}
                data-cell={index}
                onclick={() => choose(item)}
                oncontextmenu={onvariant
                  ? (event) => {
                      event.preventDefault()
                      onvariant?.(item)
                    }
                  : undefined}
                ondblclick={() => choose(item, true)}
                onkeydown={(event) => navigate(event, index)}
                {@attach tooltip([item.id, item.alias, ...item.tags, reason].filter(Boolean).join('\n'))}
              >
                {#if preview}
                  {#if url}<img src={url} alt="" />
                  {:else}
                    <span class="empty">
                      {t(url === null ? 'EDITOR_ModelPreview_Unavailable' : 'EDITOR_ModelPreview_Pending')}
                    </span>
                  {/if}
                {/if}
                <span class="name">{mapEditor ? item.modelName : item.id}</span>
                {#if !preview && aliases && item.alias}<span class="alias">{item.alias}</span>{/if}
                {#if !preview && tags && item.tags.length}<span class="alias">{item.tags.join(', ')}</span>{/if}
              </button>
            {/each}
          </div>
        {/snippet}
      </Rows>
    </div>
  {/if}
</div>

<style>
  .browser {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    height: 100%;
    min-height: 0;
    overflow: auto;
  }
  .controls {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    flex-wrap: wrap;
  }
  .size {
    width: 6rem;
  }
  .controls :global([aria-pressed='true']) {
    background: var(--kit-accent);
  }
  .grid {
    display: flex;
    flex: 1;
    min-height: 8rem;
    border: 1px solid var(--kit-line);
  }
  .grid :global(.rows) {
    flex: 1;
  }
  .line {
    display: flex;
    align-items: start;
    gap: 0.5rem;
    width: 100%;
  }
  .model {
    font: inherit;
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0 0.25rem;
    width: 100%;
    height: 1.6rem;
    cursor: pointer;
    background: none;
    color: inherit;
    border: none;
  }
  .model.preview {
    flex-direction: column;
    padding: 0;
    gap: 0.2rem;
    max-width: var(--size);
    height: auto;
  }
  .model:hover {
    background: var(--ImGui_Selection_Hover);
  }
  .model[aria-pressed='true'] {
    background: var(--ImGui_Selection);
  }
  .model:focus-visible {
    outline: 1px solid var(--kit-text);
    outline-offset: -1px;
  }
  .model.preview:is(:hover, [aria-pressed='true']) {
    outline: 2px solid var(--kit-accent);
    outline-offset: -2px;
  }
  .empty,
  img {
    width: 100%;
    aspect-ratio: 1/1;
    object-fit: contain;
  }
  .empty {
    display: grid;
    place-content: center;
    background: var(--kit-faint);
    overflow-wrap: anywhere;
    min-width: 0;
  }
  .name,
  .alias {
    max-width: 100%;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    line-height: 1.45rem;
  }
  .alias {
    color: var(--kit-muted);
  }
</style>
