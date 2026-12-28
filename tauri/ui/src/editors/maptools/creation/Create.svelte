<script lang="ts">
  import { resource } from '$lib/api'
  import { ErrorPanel, Select, Tabs, t } from '$lib/kit'
  import { useMaps, isOf } from '../../map/ui/shared.svelte'
  import { l, m, pt } from './shared'
  import Blank from './Blank.svelte'
  import Grid from './Grid.svelte'
  import Point from './Point.svelte'

  const { api, view } = useMaps()
  const maps = resource(() => api.call('map/create/maps', view.view), {
    outdated: (event) => isOf(event, api.id, view.view) || (event.kind === 'doc-changed' && event.project === api.id),
  })
  let selected = $state<number>()
  let tab = $state('blank')
  let busy = $state(false)
  const items = $derived(maps.value ?? [])
  const map = $derived(
    selected === undefined ? (items.find((v) => v.active) ?? items[0]) : items.find((v) => v.target.map === selected),
  )
  const tabs = $derived([
    { id: 'blank', label: m('Tab_Create') },
    { id: 'grid', label: m('Tab_Mass_Create') },
    { id: 'point', label: pt('Tab') },
  ])
</script>

{#if maps.error}<ErrorPanel error={maps.error} onretry={maps.refresh} />
{:else if items.length}
  <div class="maps">
    <Select
      label={m('Target_Map_Header')}
      text={l('Choose')}
      value={map ? String(map.target.map) : ''}
      options={items.map((v) => ({ value: String(v.target.map), label: v.name }))}
      disabled={busy}
      onselect={(v) => (selected = Number(v))}
    />
  </div>
  {#if map}
    <Tabs
      {tabs}
      selected={tab}
      label={t('MAP_ToolWindow_Create')}
      onselect={(id) => {
        if (!busy) tab = id
      }}
    >
      {#snippet children(id)}
        {#key map.target.map}
          {#if id === 'blank'}<Blank {map} bind:busy />
          {:else if id === 'grid'}<Grid {map} bind:busy />
          {:else}<Point {map} bind:busy />{/if}
        {/key}
      {/snippet}
    </Tabs>
  {/if}
{:else if maps.value}<p>{l('Empty')}</p>{/if}

<style>
  .maps {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    margin-block: 0.35rem 0.5rem;
  }
</style>
