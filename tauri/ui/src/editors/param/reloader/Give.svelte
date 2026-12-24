<!-- Gives the selected items, or the selected SpEffect, to the player in the running game (`ItemGib.cs`, `SpEffectGib.cs`). -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { ErrorPanel, Tabs, t } from '$lib/kit'
  import { useView } from '$lib/shell'
  import { panelOutdated } from '../ui_shell_lists/shared'
  import Items from './Items.svelte'
  import SpEffects from './SpEffects.svelte'

  const api = useProject()
  const view = useView()
  const panel = resource(() => api.call('param/give/panel', { view: view.view }), {
    outdated: panelOutdated(api.id, () => view.view),
  })
  const tabs = $derived([
    ...(panel.value?.items ? [{ id: 'items', label: t('PARAM_Tools_Give_Tab_Items') }] : []),
    ...(panel.value?.spEffects ? [{ id: 'spEffects', label: t('PARAM_Tools_Give_Tab_SpEffects') }] : []),
  ])
  let page = $state('items')
</script>

{#if panel.error}
  <ErrorPanel error={panel.error} onretry={panel.refresh} />
{:else if panel.value && tabs.length}
  {const { items, spEffects, unavailable } = $derived(panel.value)}
  <Tabs {tabs} bind:selected={page} label={t('PARAM_Tools_Give_Header')}>
    {#snippet children(id)}
      {#if id === 'items' && items}
        <Items {items} {unavailable} />
      {:else if spEffects}
        <SpEffects {spEffects} {unavailable} />
      {/if}
    {/snippet}
  </Tabs>
{/if}
