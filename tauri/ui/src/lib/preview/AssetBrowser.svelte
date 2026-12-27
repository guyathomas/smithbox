<!-- All assets of the game, as names or as pictures. A section of an editor's tools. C#: AssetBrowserTool. -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Alias, Button, EmptyState, ErrorPanel, SearchField, t } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import type { AssetRow } from '../../bindings/ed-preview/model_previews'
  import Cells from './Cells.svelte'
  import ModelPreviewGrid from './ModelPreviewGrid.svelte'

  interface Props {
    /** What a double click does. */
    hint: string
    onactivate: (asset: AssetRow) => void
  }

  const { hint, onactivate }: Props = $props()

  const api = useProject()
  const settings = liveSettings()

  let filter = $state({ text: '', exact: false })
  let selected = $state<string>()

  const found = resource(() => api.call('preview/assets', { filter: filter.text, exact: filter.exact }), {
    outdated: () => false,
  })
  const assets = $derived(found.value ?? [])
  const entries = $derived(assets.map((asset) => ({ ...asset, kind: 'Asset' as const })))
  const withPictures = $derived(settings.value?.Interface_Asset_Browser_Use_Previews)
  const modes = [
    [false, 'EDITOR_ModelPreview_List_Mode'],
    [true, 'EDITOR_ModelPreview_Preview_Mode'],
  ] as const
</script>

<div class="browser">
  <p>{hint}</p>
  {#if withPictures !== undefined}
    <div class="modes">
      {#each modes as [pictures, text] (text)}
        <Button
          tip={t(`${text}_TT`)}
          primary={withPictures === pictures}
          aria-pressed={withPictures === pictures}
          onclick={() => settings.change({ Interface_Asset_Browser_Use_Previews: pictures })}
        >
          {t(text)}
        </Button>
      {/each}
    </div>
    <div class="search">
      <SearchField
        value={filter.text}
        exact={filter.exact}
        label={t('PREVIEW_Assets')}
        onfilter={(text, exact) => (filter = { text, exact })}
      />
    </div>
    {#if found.error}
      <ErrorPanel error={found.error} onretry={found.refresh} />
    {:else if found.value && !assets.length}
      <EmptyState title={t('PREVIEW_Assets_No_Match')} />
    {:else if withPictures}
      <ModelPreviewGrid
        {entries}
        label={t('PREVIEW_Assets')}
        bind:selected
        onactivate={({ id, alias = '' }) => onactivate({ id, alias })}
      />
    {:else}
      <Cells
        items={assets}
        id={(asset) => asset.id}
        label={t('PREVIEW_Assets')}
        {selected}
        onselect={(asset) => (selected = asset.id)}
        {onactivate}
      >
        {#snippet cell(asset)}
          <span>{asset.id}</span>
          {#if asset.alias}<Alias text={asset.alias} mode="cut" />{/if}
        {/snippet}
      </Cells>
    {/if}
  {/if}
</div>

<style>
  .browser {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    height: 100%;
    min-height: 0;
  }

  p {
    margin: 0;
  }

  .modes {
    display: flex;
    gap: 0.4rem;
  }

  .search {
    flex: none;
  }
</style>
