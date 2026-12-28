<!-- Brings parts and textures of other maps into the one that the view shows (`MapPartTransferTool.cs`,
     `MapTextureTransferTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Checkbox, t, Tabs } from '$lib/kit'
  import ChooseParts from '../../maptools/transfer/Parts.svelte'
  import ChooseTextures from '../../maptools/transfer/Textures.svelte'
  import { useMaps } from '../ui/shared.svelte'
  import Parts from './Parts.svelte'
  import { partsOf, texturesOf } from './state.svelte'
  import Textures from './Textures.svelte'

  const { api, view } = useMaps()
  const shown = $derived(partsOf(api.id, view.view))
  const images = $derived(texturesOf(api.id, view.view))
  // Which games have it doesn't change
  const textures = resource(() => api.call('map/texture-transfer/state', { view: view.view }))
  const tabs = $derived([
    { id: 'parts', label: t('MAP_ToolWindow_Tab_Parts') },
    ...(textures.value?.isSupported ? [{ id: 'textures', label: t('MAP_ToolWindow_Tab_Textures') }] : []),
  ])
</script>

<Tabs label={t('MAP_ToolWindow_Transfer')} {tabs} bind:selected={() => shown.tab, (tab) => (shown.tab = tab)}>
  {#snippet children(tab)}
    <div class="tool">
      <Checkbox
        checked={shown.chooseDestination}
        onchange={(value) => (shown.chooseDestination = value)}
        disabled={shown.running.running || images.scanning.running || images.adding.running}
        tip={t('MAP_Transfer_PickDestination_TT')}
      >
        {t('MAP_Transfer_PickDestination')}
      </Checkbox>
      {#if shown.chooseDestination}
        {#if tab === 'parts'}
          <ChooseParts />
        {:else}
          <ChooseTextures />
        {/if}
      {:else if tab === 'parts'}
        <Parts />
      {:else}
        <Textures />
      {/if}
    </div>
  {/snippet}
</Tabs>

<style>
  .tool {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.6rem;
    min-height: 0;
    padding: 0.6rem;
    overflow: auto;
  }

  .tool :global(p) {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .tool :global(.buttons) {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  .tool :global(.warning) {
    color: var(--ImGui_Warning_Text_Color);
  }

  .tool :global(.report) {
    white-space: pre-line;
  }

  .tool :global(ul) {
    max-height: 12rem;
    margin: 0;
    padding-left: 1.2rem;
    overflow: auto;
    color: var(--kit-muted);
    overflow-wrap: anywhere;
  }
</style>
