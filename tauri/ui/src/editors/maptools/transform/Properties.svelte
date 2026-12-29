<script lang="ts">
  import { Button, Tabs, t } from '$lib/kit'
  import { run, useMaps, useSelection } from '../../map/ui/shared.svelte'
  import { assign, l, title } from './shared'
  import Game from '../visibility/Game.svelte'
  const { api, view } = useMaps()
  const selection = useSelection(api, () => view.view)
  const disabled = $derived(!selection.value?.objects.length && l('Select'))
  const fields = {
    Display: ['DisplayGroups', 'DrawGroups', 'CollisionMask'],
    Logic: ['EntityId', 'EntityGroupIds'],
    Game_Visibility: [],
  } as const
  const tabs = $derived(Object.keys(fields).map((id) => ({ id, label: title('Property_Actions_' + id + '_Tab') })))
  let tab = $state<keyof typeof fields>('Display')
  let busy = $state(false)
  let report = $state('')

  async function below() {
    busy = true
    report = ''
    try {
      report = await assign(api, view.view)
    } finally {
      busy = false
    }
  }
</script>

<div>
  <Tabs {tabs} label={title('Property_Actions')} selected={tab} onselect={(v) => (tab = v as keyof typeof fields)} />
  {#if tab === 'Game_Visibility'}<Game />{/if}
  {#each fields[tab] as field (field)}
    <Button
      disabled={disabled || busy}
      onclick={() => run(api.call('map/transform/clear', { view: view.view, field }))}
    >
      {l('Clear' + field)}
    </Button>
  {/each}
  {#if tab === 'Logic'}
    <Button disabled={disabled || busy} tip={t('MAP_AssignCollisionBelow_TT')} onclick={() => run(below())}>
      {t('MAP_AssignCollisionBelow')}
    </Button>
    {#if report}<span role="status">{report}</span>{/if}
  {/if}
</div>

<style>
  div {
    display: grid;
    gap: 0.42rem;
    grid-template-columns: minmax(0, 1fr);
  }
</style>
