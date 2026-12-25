<!-- Every cell of the layout. A click selects it and shows it in the viewer. -->
<script lang="ts">
  import { Rows, SearchField, Section, t } from '$lib/kit'
  import type { CellInfo, CellRect, LayoutInfo } from '../../../bindings/ed-texture/layouts'

  interface Props {
    layout: LayoutInfo
    onshow: (cells: number[], rect?: CellRect) => void
  }
  let { layout, onshow }: Props = $props()

  let isOpen = $state(true)
  let search = $state.raw({ text: '', exact: false })
  const selected = $derived(new Set(layout.selected))
  const cells = $derived.by(() => {
    const text = search.text.toLowerCase()
    const isMatch = (name: string) => (search.exact ? name === text : name.includes(text))
    return text ? layout.cells.filter(({ name }) => isMatch(name.toLowerCase())) : layout.cells
  })

  function click({ id, rect }: CellInfo, { shiftKey }: MouseEvent) {
    if (!shiftKey) onshow([id], rect)
    else onshow(selected.has(id) ? layout.selected.filter((other) => other !== id) : [...layout.selected, id], rect)
  }
  const placeOf = ({ x, y, width, height }: CellRect) => `(${x}, ${y}  ${width}x${height})`
</script>

{#snippet row(index: number)}
  {const cell = $derived(cells[index]!)}
  <button
    type="button"
    class={{ selected: selected.has(cell.id) }}
    aria-pressed={selected.has(cell.id)}
    onclick={(event) => click(cell, event)}
  >
    {cell.name}
    {placeOf(cell.rect)}{cell.half ? ' ½' : ''}
  </button>
{/snippet}

<Section title={t('TEXVIEW_Layout_Cells_Header')} tip={t('TEXVIEW_Layout_Cells_Header_TT')} bind:open={isOpen}>
  {#if isOpen}
    <SearchField
      value={search.text}
      exact={search.exact}
      onfilter={(text, exact) => (search = { text, exact })}
      label={t('TEXVIEW_List_Search', t('TEXVIEW_Layout_Cells_Header'))}
    />
    <div class="list">
      <Rows count={cells.length} {row} role="group" aria-label={t('TEXVIEW_Layout_Cells_Header')} />
    </div>
  {/if}
</Section>

<style>
  .list {
    display: grid;
    height: 20rem;
  }

  button {
    overflow: hidden;
    width: 100%;
    padding: 0 0.3rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }

  button:hover {
    background: var(--ImGui_Selection_Hover);
  }

  button.selected {
    background: var(--ImGui_Selection);
  }
</style>
