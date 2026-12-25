<!-- The first selected cell. Its rectangle is put on every selected cell, its name only on this one. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Checkbox, RangeField, t, TextField, tooltip } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { CellChange, CellInfo, CellNumber, LayoutInfo } from '../../../bindings/ed-texture/layouts'
  import { run } from '../ui/shared.svelte'
  import { aliasesOf } from './shared.svelte'

  let { layout, selected }: { layout: LayoutInfo; selected: CellInfo[] } = $props()

  const api = useProject()
  const view = useView()
  const cell = $derived(selected[0]!)
  const isFixed = $derived(layout.problem !== null)
  const aliases = $derived(aliasesOf(layout.cells, cell).filter(({ id }) => id !== cell.id))
  const change = (cells: CellInfo[], change: CellChange) =>
    api.call('texture/layout/change', { view: view.view, cells: cells.map(({ id }) => id), change })

  interface NumberRow {
    field: CellNumber
    label: string
    value: number
    min?: number
  }
  const numbers = $derived<NumberRow[]>([
    { field: 'x', label: t('TEXVIEW_Layout_Field_X'), value: cell.rect.x },
    { field: 'y', label: t('TEXVIEW_Layout_Field_Y'), value: cell.rect.y },
    { field: 'width', label: t('TEXVIEW_Layout_Field_Width'), value: cell.rect.width, min: 1 },
    { field: 'height', label: t('TEXVIEW_Layout_Field_Height'), value: cell.rect.height, min: 1 },
  ])
  const originals = $derived<NumberRow[]>(
    cell.original
      ? [
          { field: 'originalWidth', label: t('TEXVIEW_Layout_Field_Original_Width'), value: cell.original[0] },
          { field: 'originalHeight', label: t('TEXVIEW_Layout_Field_Original_Height'), value: cell.original[1] },
        ]
      : [],
  )
  const LARGEST = 2 ** 31 - 1
</script>

{#snippet number({ field, label, value, min = -LARGEST }: NumberRow)}
  <span {@attach tooltip(t('TEXVIEW_Layout_Field_Rect_TT'))}>{label}</span>
  <RangeField
    {value}
    range={{ min, max: LARGEST, perUnit: 1 }}
    bare
    {label}
    disabled={isFixed}
    onchange={(value) => change(selected, { kind: 'Number', field, value })}
  />
{/snippet}

<div class="fields">
  {#key cell.id}
    <span {@attach tooltip(t('TEXVIEW_Layout_Field_Name_TT'))}>{t('TEXVIEW_Layout_Field_Name')}</span>
    <TextField
      value={cell.name}
      target={cell}
      label={t('TEXVIEW_Layout_Field_Name')}
      disabled={isFixed}
      maxlength={255}
      oncommit={(name, cell) => change([cell], { kind: 'Name', name })}
    />
    {#each numbers as row (row.field)}{@render number(row)}{/each}
    {#if cell.half !== null}
      <span {@attach tooltip(t('TEXVIEW_Layout_Field_Half_TT'))}>{t('TEXVIEW_Layout_Field_Half')}</span>
      <Checkbox
        checked={cell.half}
        label={t('TEXVIEW_Layout_Field_Half')}
        tip={t('TEXVIEW_Layout_Field_Half_TT')}
        disabled={isFixed}
        onchange={(half) => run(change(selected, { kind: 'Half', half }))}
      />
    {/if}
    {#each originals as row (row.field)}{@render number(row)}{/each}
  {/key}
</div>
{#if aliases.length}
  <p>{t('TEXVIEW_Layout_Aliases', aliases.map(({ name }) => name).join(', '))}</p>
{/if}

<style>
  .fields {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    align-items: center;
    gap: 0.3rem 0.6rem;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
