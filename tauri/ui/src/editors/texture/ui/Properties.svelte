<!-- The selected texture's entry in the TPF and what its image is (`TexProperties.cs`). -->
<script lang="ts">
  import { EmptyState, ErrorPanel, t } from '$lib/kit'
  import { PropertyGrid } from '$lib/props'
  import { keyText } from '$lib/shell'
  import { useTextures } from './shared.svelte'

  const textures = useTextures()
  const { view, answer } = textures
  const panel = $derived(textures.panel)
  const texture = $derived(panel?.view.texture ?? null)
  const target = $derived(
    texture === null ? undefined : { source: 'texture/texture', objects: [texture], view: view.view },
  )
</script>

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel}
  <div class="page">
    <p>{t('TEXVIEW_Properties_Controls_Hint', keyText('TextureViewer_Reset_Zoom_Level') || '-')}</p>
    <div class="grid">
      {#if target}
        <PropertyGrid
          {target}
          history={view.history}
          label={t('TEXVIEW_Properties_Header_Properties', panel.texture?.name ?? '')}
        />
      {:else}
        <EmptyState title={t('TEXVIEW_No_Texture')} />
      {/if}
    </div>
  </div>
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .grid {
    flex: 1;
    min-height: 0;
  }

  p {
    margin: 0;
    padding: 0.4rem;
    color: var(--kit-muted);
    white-space: pre-line;
  }
</style>
