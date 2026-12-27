<!-- The files that list something for each map, a tab for each kind that the project has (`MapListsTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { ErrorPanel, t, Tabs } from '$lib/kit'
  import type { MapListFileKind } from '../../../bindings/ed-maptools/list_files'
  import { useMaps } from '../ui/shared.svelte'
  import EntryLists from './EntryLists.svelte'
  import { choicesOf } from './files.svelte'
  import LoadLists from './LoadLists.svelte'
  import PartTokens from './PartTokens.svelte'

  const { api, view } = useMaps()
  const choices = $derived(choicesOf(api.id, view.view))
  const kinds = resource(() => api.call('map/list-files/kinds'))

  const all: { id: MapListFileKind; label: string }[] = [
    { id: 'LoadLists', label: 'MAP_LoadLists_Header' },
    { id: 'EntryLists', label: 'MAP_EntryFileLists_Header' },
    { id: 'PartTokens', label: 'MAP_PartTokenLists_Header' },
  ]
  const tabs = $derived(
    all.filter(({ id }) => kinds.value?.includes(id)).map(({ id, label }) => ({ id, label: t(label) })),
  )
</script>

{#if kinds.error && !kinds.value}
  <ErrorPanel error={kinds.error} onretry={kinds.refresh} />
{:else if tabs[0]}
  <Tabs
    label={t('MAP_ToolWindow_Map_Lists')}
    {tabs}
    bind:selected={() => choices.tab ?? tabs[0]!.id, (tab) => (choices.tab = tab as MapListFileKind)}
  >
    {#snippet children(tab)}
      <div class="tool">
        {#if tab === 'LoadLists'}
          <LoadLists />
        {:else if tab === 'EntryLists'}
          <EntryLists />
        {:else}
          <PartTokens />
        {/if}
      </div>
    {/snippet}
  </Tabs>
{/if}

<style>
  .tool {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
    container-type: inline-size;
  }

  .tool :global(p) {
    margin: 0;
  }
</style>
