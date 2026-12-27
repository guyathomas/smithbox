<!-- Pictures of models, of which one can be picked. C#: ModelPreviewBrowser. -->
<script lang="ts" module>
  import type { ModelToPreview } from '../../bindings/ed-preview/model_previews'

  export interface PreviewEntry extends ModelToPreview {
    alias?: string
  }
</script>

<script lang="ts">
  import { Button, ErrorPanel, RangeField, t, tooltip } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import Cells from './Cells.svelte'
  import { keyOf, modelPictures, nearby } from './pictures.svelte'

  interface Props {
    entries: readonly PreviewEntry[]
    label: string
    /** The id of the one that is picked. */
    selected?: string
    /** Enter or a double click. */
    onactivate: (entry: PreviewEntry) => void
  }

  let { entries, label, selected = $bindable(), onactivate }: Props = $props()

  const sizes = { min: 64, max: 512, step: 1 }

  const settings = liveSettings()
  const pictures = modelPictures()

  let width = $state(0)
  let range = $state({ first: 0, last: 0 })

  /** The setting is for a scale of 1, at which 16 pixels are one rem. */
  const size = $derived(
    Math.min(sizes.max, Math.max(sizes.min, settings.value?.Interface_Model_Preview_Size ?? 150)) / 16,
  )
  const pixels = $derived(size * parseFloat(getComputedStyle(document.documentElement).fontSize))
  const columns = $derived(Math.max(1, Math.floor(width / (pixels + 8))))

  // Several of one id are told apart by their maps
  const key = (entry: PreviewEntry) => keyOf(entry)
  const picked = $derived(entries.find((entry) => entry.id === selected))
  $effect(() => {
    const near = nearby(entries, range.first, range.last)
    pictures.show(near.map(({ id, kind, map }) => ({ id, kind, map })))
  })
</script>

<div class="options">
  <span {@attach tooltip(t('EDITOR_ModelPreview_Size_TT'))}>{t('EDITOR_ModelPreview_Size')}</span>
  <RangeField
    value={settings.value?.Interface_Model_Preview_Size ?? 150}
    range={sizes}
    label={t('EDITOR_ModelPreview_Size')}
    live
    bare
    onchange={(value) => settings.change({ Interface_Model_Preview_Size: value })}
  />
  <Button tip={t('EDITOR_ModelPreview_Refresh_TT')} onclick={pictures.refresh}>
    {t('EDITOR_ModelPreview_Refresh')}
  </Button>
</div>
{#if pictures.error}
  <ErrorPanel error={pictures.error} onretry={pictures.again} />
{:else}
  <Cells
    items={entries}
    id={key}
    {label}
    {columns}
    rowHeight={size + 1.75}
    selected={picked && key(picked)}
    onselect={(entry) => (selected = entry.id)}
    {onactivate}
    onrange={(first, last) => (range = { first, last })}
    bind:width
  >
    {#snippet cell(entry)}
      {const picture = $derived(pictures.of(entry))}
      <div
        class="model"
        style:--size="{size}rem"
        {@attach tooltip([entry.id, entry.alias, picture.reason].filter(Boolean).join('\n'))}
      >
        {#if picture.url}
          <img src={picture.url} alt="" draggable="false" />
        {:else}
          <div class="none">
            {t(picture.reason === undefined ? 'EDITOR_ModelPreview_Pending' : 'EDITOR_ModelPreview_Unavailable')}
          </div>
        {/if}
        <span class="kit-cut">{entry.id}</span>
      </div>
    {/snippet}
  </Cells>
{/if}

<style>
  .options {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0.4rem 0.6rem;
  }

  .options :global(.number) {
    width: 5rem;
  }

  .model {
    display: flex;
    flex-direction: column;
    width: var(--size);
    max-width: 100%;
    margin: auto;
  }

  img,
  .none {
    width: 100%;
    height: var(--size);
    object-fit: contain;
  }

  .none {
    display: grid;
    place-items: center;
    border: 1px solid var(--kit-line);
    color: var(--kit-muted);
  }
</style>
