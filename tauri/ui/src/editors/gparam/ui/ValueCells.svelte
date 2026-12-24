<!-- One value: its number, its ID, its time of day and itself. -->
<script lang="ts">
  import type { Cell, HistoryId, ListRow, ProjectApi, PropertyRow, Widget } from '$lib/api'
  import { t } from '$lib/kit'
  import { GridEdits, Value, type Place } from '$lib/props'
  import type { GparamFieldInfo } from '../../../bindings/ed-gparam/ui'

  interface Props {
    api: ProjectApi
    row: ListRow
    /** Undefined until it is known how the values are edited. */
    info: GparamFieldInfo | undefined
    /** Whether there is a column for the time of day. */
    hasTime: boolean
    /** Whether the file has any. */
    hasTimes: boolean
    history: HistoryId
  }

  let { api, row, info, hasTime, hasTimes, history }: Props = $props()

  // One for each row: what was refused is shown at the row
  const grid = $derived(new GridEdits(api, () => undefined))

  const placeOf = (path: string): Place => ({
    target: { source: 'gparam/value', objects: [row.id] },
    history,
    path,
  })
  const cellOf = (text: string[]): Cell => ({ text, mixed: false, differs: false, conflict: false })
  const rowOf = (path: string, label: string, widget: Widget): PropertyRow => ({
    path,
    name: path,
    label: `${t(label)} (${row.cells[0]})`,
    help: '',
    depth: 0,
    widget,
    cells: [],
    readOnly: false,
    children: 0,
    decorations: [],
  })
  const number = (step: number): Widget => ({ kind: 'Number', step })
</script>

{#snippet value(path: string, label: string, widget: Widget, text: string[])}
  <span class="field"><Value row={rowOf(path, label, widget)} cell={cellOf(text)} place={placeOf(path)} {grid} /></span>
{/snippet}

<span class="cells">
  <span class="kit-cut">{row.cells[0]}</span>
  {#if row.cells.length > 3}
    {@render value('ID', 'GPARAM_ValueList_Row_ID_Header', number(1), row.cells.slice(1, 2))}
    {#if hasTime}
      {#if hasTimes}
        {@render value('TimeOfDay', 'GPARAM_ValueList_Row_Time_of_Day_Header', number(0.1), row.cells.slice(2, 3))}
      {:else}
        <span></span>
      {/if}
    {/if}
    {#if info}
      {@render value('Value', 'GPARAM_ValueList_Row_Value_Header', info.widget, row.cells.slice(3))}
    {/if}
  {/if}
</span>

<style>
  .cells {
    display: grid;
    flex: 1;
    grid-template-columns: var(--columns);
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
  }

  .field {
    display: flex;
    position: relative;
    min-width: 0;
  }

  /* It must not move the field, nor be covered by those beside it */
  .field :global(.kit-message) {
    position: absolute;
    top: 100%;
    left: 0;
    z-index: 1;
    width: max-content;
    max-width: 20rem;
  }
</style>
