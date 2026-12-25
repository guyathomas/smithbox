<!-- Columns and rows of new cells, numbered one after the other. -->
<script lang="ts">
  import { Button, Checkbox, RangeField, Section, t, TextField, tooltip } from '$lib/kit'
  import type { CellGrid } from '../../../bindings/ed-texture/layouts'
  import { run } from '../ui/shared.svelte'
  import type { Place } from '../ui/transfer'

  let { place }: { place: Place } = $props()
  const { api, view, shared } = $derived(place)
  const { grid } = $derived(shared)
  let isOpen = $state(false)

  type Key<V> = { [K in keyof CellGrid]: CellGrid[K] extends V ? K : never }[keyof CellGrid]
  interface Row<V> {
    key: Key<V>
    text: string
    tip: string
    min?: number
    max?: number
  }
  const LARGEST = 2 ** 31 - 1
  const sizes: Row<number>[] = [
    { key: 'x', text: 'Origin_X', tip: 'Origin' },
    { key: 'y', text: 'Origin_Y', tip: 'Origin' },
    { key: 'columns', text: 'Columns', tip: 'Count', min: 1, max: 256 },
    { key: 'rows', text: 'Rows', tip: 'Count', min: 1, max: 256 },
    { key: 'width', text: 'Cell_Width', tip: 'Cell', min: 1 },
    { key: 'height', text: 'Cell_Height', tip: 'Cell', min: 1 },
    { key: 'spacing', text: 'Spacing', tip: 'Spacing' },
  ]
  const names: Row<string>[] = [
    { key: 'prefix', text: 'Prefix', tip: 'Name' },
    { key: 'suffix', text: 'Suffix', tip: 'Name' },
  ]
  const counts: Row<number>[] = [
    { key: 'digits', text: 'Digits', tip: 'Name', min: 1, max: 12 },
    { key: 'start', text: 'Start_Id', tip: 'Name', min: 0, max: Number.MAX_SAFE_INTEGER },
  ]
  const set = (change: Partial<CellGrid>) => (shared.grid = { ...shared.grid, ...change })

  async function fill() {
    shared.grid = await api.call('texture/layout/grid', { view, grid: shared.grid })
  }
  async function generate() {
    const count = await add()
    shared.result = { message: t('TEXVIEW_Layout_Status_Generated', count), failed: [] }
  }
  /** How many it adds: those it adds are selected then. */
  async function add(): Promise<number> {
    if (!(await api.call('texture/layout/generate', { view, grid: shared.grid }))) return 0
    const { layout } = await api.call('texture/layout/state', { view })
    return layout?.selected.length ?? 0
  }
</script>

{#snippet number({ key, text, tip, min = -LARGEST, max = LARGEST }: Row<number>)}
  {const label = $derived(t(`TEXVIEW_Layout_Grid_${text}`))}
  <span {@attach tooltip(t(`TEXVIEW_Layout_Grid_${tip}_TT`))}>{label}</span>
  <RangeField
    value={grid[key]}
    range={{ min, max, perUnit: 1 }}
    bare
    {label}
    onchange={(value) => set({ [key]: value })}
  />
{/snippet}

<Section title={t('TEXVIEW_Layout_Grid_Header')} tip={t('TEXVIEW_Layout_Grid_Header_TT')} bind:open={isOpen}>
  {#if isOpen}
    <div class="fields">
      {#each sizes as row (row.key)}{@render number(row)}{/each}
      {#each names as { key, text, tip } (key)}
        {const label = $derived(t(`TEXVIEW_Layout_Grid_${text}`))}
        <span {@attach tooltip(t(`TEXVIEW_Layout_Grid_${tip}_TT`))}>{label}</span>
        <TextField value={grid[key]} {label} maxlength={128} oncommit={(text) => void set({ [key]: text })} />
      {/each}
      {#each counts as row (row.key)}{@render number(row)}{/each}
    </div>
    <Checkbox
      checked={grid.skipOccupied}
      tip={t('TEXVIEW_Layout_Grid_Skip_Occupied_TT')}
      onchange={(on) => set({ skipOccupied: on })}
    >
      {t('TEXVIEW_Layout_Grid_Skip_Occupied')}
    </Checkbox>
    <div class="actions">
      <Button tip={t('TEXVIEW_Layout_Grid_From_Selected_TT')} onclick={() => run(fill())}>
        {t('TEXVIEW_Layout_Grid_From_Selected')}
      </Button>
      <Button tip={t('TEXVIEW_Layout_Grid_Generate_TT')} onclick={() => run(generate())}>
        {t('TEXVIEW_Layout_Grid_Generate')}
      </Button>
    </div>
  {/if}
</Section>

<style>
  .fields {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    align-items: center;
    gap: 0.3rem 0.6rem;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }
</style>
