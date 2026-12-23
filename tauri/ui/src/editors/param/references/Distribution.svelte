<!-- How often each value of a field is in the selected rows (`ParamStatisticsMenu`). -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Button, Dialog, ErrorPanel, t, Table } from '$lib/kit'

  let { view, field, onclose }: { view: number; field: string; onclose: () => void } = $props()

  const api = useProject()
  const answer = resource(() => api.call('param/references/distribution', { view, field }))

  let byCount = $state(false)
  const values = $derived.by(() => {
    const values = answer.value?.values ?? []
    return byCount ? values.toSorted((a, b) => b.count - a.count) : values
  })

  const columns = $derived([
    { id: 'value', label: t('PARAM_StatisticsMenu_Value_Count'), share: 2 },
    // It has spaces in front, for a text with columns
    { id: 'count', label: t('PARAM_StatisticsMenu_Count').trim() },
  ])
  const shown = 16
</script>

<Dialog
  bind:open={() => true, (open) => !open && onclose()}
  title={t('PARAM_StatisticsMenu_Occurences', field)}
  width={26}
>
  {#if answer.error}
    <ErrorPanel error={answer.error} onretry={answer.refresh} />
  {:else if answer.value}
    <div class="sort">
      <Button aria-pressed={!byCount} primary={!byCount} onclick={() => (byCount = false)}>
        {t('PARAM_StatisticsMenu_Action_Sort_Value')}
      </Button>
      <Button aria-pressed={byCount} primary={byCount} onclick={() => (byCount = true)}>
        {t('PARAM_StatisticsMenu_Action_Sort_Count')}
      </Button>
    </div>
    <div class="table" style:height="calc({Math.min(values.length, shown) + 1} * var(--kit-row) + 4px)">
      <Table
        {columns}
        label={t('PARAM_StatisticsMenu_Occurences', field)}
        count={values.length}
        key={(index) => values[index]!.value}
        rowHeight={1.5}
      >
        {#snippet cell(index, column)}
          {const { value, count } = $derived(values[index]!)}
          <span class="kit-selectable">
            {column.id === 'value' ? value : `${count}${t('PARAM_StatisticsMenu_Times')}`}
          </span>
        {/snippet}
      </Table>
    </div>
  {/if}
</Dialog>

<style>
  .sort {
    display: flex;
    gap: 0.4rem;
    margin-bottom: 0.5rem;
  }

  .table {
    display: flex;
    max-height: calc(100vh - 14rem);
    font-variant-numeric: tabular-nums;
  }
</style>
