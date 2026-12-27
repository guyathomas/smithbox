<!-- Which axes the keys and menus that put objects on a grid change (`AdjustToGridAction.cs`). -->
<script lang="ts">
  import { Button, Checkbox, Dialog, Section, Select, t } from '$lib/kit'
  import { report, settingsOf } from '$lib/shell'
  import type { GridKind } from '../../../bindings/ed-maptools/selection'
  import type { ViewportGridSettings } from '../../../bindings/sb-settings/settings'
  import { useMaps, useSelection } from '../ui/shared.svelte'
  import { choicesOf, grids } from './state.svelte'

  let { onclose }: { onclose: () => void } = $props()

  const { api, view } = useMaps()
  const settings = settingsOf(['MapEditor_Grids'])
  const selection = useSelection(api, () => view.view)
  let open = $state(true)
  $effect(() => {
    if (!open) onclose()
  })

  const choices = $derived(choicesOf(api.id, view.view))
  const all = $derived(settings.values.MapEditor_Grids)
  const grid = $derived(all?.[choices.grid])
  function change(to: Partial<ViewportGridSettings>) {
    if (all && grid) settings.set({ MapEditor_Grids: { ...all, [choices.grid]: { ...grid, ...to } } })
  }
  const axes = ['X', 'Y', 'Z'] as const

  let isMoving = $state(false)
  async function move() {
    isMoving = true
    try {
      await api.call('map/selection/adjust-to-grid', { view: view.view, grid: choices.grid })
    } catch (error) {
      report(error)
    } finally {
      isMoving = false
    }
  }
</script>

<Dialog bind:open title={t('MAPSEL_Configure_Grid')} width={26}>
  <div class="page">
    <Section title={t('MAPSEL_Target_Grid')} tip={t('MAPSEL_Target_Grid_TT')}>
      <Select
        value={choices.grid}
        options={grids.map((grid) => ({ value: grid, label: t(`MAPSEL_Grid_${grid}`) }))}
        onselect={(value) => (choices.grid = value as GridKind)}
        label={t('MAPSEL_Target_Grid')}
      />
    </Section>
    {#if grid}
      {#each ['Position', 'Rotation'] as const as what (what)}
        <Section title={t(`MAPSEL_Snap_${what}`)} tip={t(`MAPSEL_Snap_${what}_TT`)}>
          <div class="axes" role="group" aria-label={t(`MAPSEL_Snap_${what}`)}>
            {#each axes as axis (axis)}
              <Checkbox
                checked={grid[`Snap${what}_${axis}`]}
                onchange={(on) => change({ [`Snap${what}_${axis}`]: on })}
              >
                {axis}
              </Checkbox>
            {/each}
          </div>
        </Section>
      {/each}
      <Section title={t('MAPSEL_Root_Axis')} tip={t('MAPSEL_Root_Axis_TT')}>
        <Select
          value={String(grid.RootAxis)}
          options={axes.map((label, value) => ({ value: String(value), label }))}
          onselect={(value) => change({ RootAxis: Number(value) })}
          label={t('MAPSEL_Root_Axis')}
        />
      </Section>
    {/if}
    <Button
      primary
      disabled={isMoving || (!selection.value?.objects.length && t('MAP_Actions_Nothing_Selected'))}
      onclick={() => void move()}
    >
      {t('MAPSEL_To_This_Grid')}
    </Button>
  </div>
</Dialog>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
  }

  .axes {
    display: flex;
    gap: 1.2rem;
  }
</style>
