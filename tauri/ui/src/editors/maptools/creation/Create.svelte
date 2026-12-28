<script lang="ts">
  import { resource } from '$lib/api'
  import { ErrorPanel, Select, Tabs, t } from '$lib/kit'
  import { useMaps, isOf } from '../../map/ui/shared.svelte'
  import { creation } from './actions.svelte'
  import { l, m, pt } from './shared'
  import Blank from './Blank.svelte'
  import Grid from './Grid.svelte'
  import Point from './Point.svelte'

  const { api, view } = useMaps()
  const maps = resource(() => api.call('map/create/maps', view.view), {
    outdated: (event) => isOf(event, api.id, view.view) || (event.kind === 'doc-changed' && event.project === api.id),
  })
  let tab = $state('blank')
  const items = $derived((maps.value ?? []).filter((v) => v.target.view === view.view))
  const active = $derived(items.find((v) => v.active))
  const instance = $derived(items[0]?.target.instance)
  const action = $derived(instance === undefined ? undefined : creation(api.id, instance))
  const map = $derived(action?.map(items))
  function chooseMap(value: string, owner: number | undefined) {
    if (!action || action.busy || instance !== owner) return
    action.target = value === 'active' ? undefined : Number(value)
  }
  const tabs = $derived([
    { id: 'blank', label: m('Tab_Create') },
    { id: 'grid', label: m('Tab_Mass_Create') },
    { id: 'point', label: pt('Tab') },
  ])
</script>

{#if maps.error}<ErrorPanel error={maps.error} onretry={maps.refresh} />
{:else if action}
  <div class="maps">
    <Select
      label={m('Target_Map_Header')}
      placeholder={t('MAP_Target_Picker_None')}
      value={action.target === undefined ? 'active' : map ? String(map.target.map) : ''}
      options={[
        {
          value: 'active',
          label: active ? t('MAP_Target_Picker_Active_Map', active.name) : t('MAP_Target_Picker_Active_Map_None'),
        },
        ...items.map((v) => ({ value: String(v.target.map), label: v.name })),
      ]}
      tip={t('MAP_Target_Picker_Active_Map_TT')}
      disabled={action.busy}
      target={instance}
      onselect={chooseMap}
    />
  </div>
  {#if map}
    <Tabs
      {tabs}
      selected={tab}
      label={t('MAP_ToolWindow_Create')}
      onselect={(id) => {
        if (!action?.busy) tab = id
      }}
    >
      {#snippet children(id)}
        {#key map.target.map}
          {#if id === 'blank'}<Blank {map} {action} />
          {:else if id === 'grid'}<Grid {map} bind:busy={action.busy} />
          {:else}<Point {map} bind:busy={action.busy} />{/if}
        {/key}
      {/snippet}
    </Tabs>
  {:else}<p>{l('ChooseMap')}</p>{/if}
{:else if maps.value}<p>{l('Empty')}</p>{/if}

<style>
  .maps {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    margin-block: 0.35rem 0.5rem;
  }
</style>
