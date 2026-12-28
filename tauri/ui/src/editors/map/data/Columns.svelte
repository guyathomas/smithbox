<script lang="ts">
  import { untrack } from 'svelte'
  import { Button, Checkbox, Dialog, SearchField } from '$lib/kit'
  import { callApp } from '$lib/api'
  import type { DataTable } from '../../../bindings/ed-map/data'
  import { caption as c } from './table'

  let { table, open = $bindable() }: { table: DataTable; open: boolean } = $props()
  let chosen = $state<string[]>(untrack(() => [...table.columns]))
  let reset = $state(false)
  let search = $state('')
  const fields = $derived(table.available.filter((name) => name.toLowerCase().includes(search.toLowerCase())))
  function toggle(name: string, checked: boolean) {
    reset = false
    chosen = checked ? [...chosen, name] : chosen.filter((col) => col !== name)
  }
  function move(at: number, delta: number) {
    const [col] = chosen.splice(at, 1)
    if (col) chosen.splice(at + delta, 0, col)
  }
  async function apply() {
    // Preserve other editors' choices, including a change while this dialog was open.
    const answer = await callApp('settings/get', { keys: ['MapDataEditor_EntryView_Columns'] })
    const columns = { ...answer.MapDataEditor_EntryView_Columns }
    if (reset) delete columns[table.key]
    else columns[table.key] = [...chosen]
    await callApp('settings/set', { values: { MapDataEditor_EntryView_Columns: columns } })
  }
</script>

<Dialog bind:open title={c('Columns')} onapply={apply}>
  <div class="pick">
    <strong>{table.key}</strong>
    <div class="row">
      <span>{c('Shown')}</span>
      <Button
        plain
        disabled={!table.custom}
        onclick={() => {
          reset = true
          chosen = []
        }}
      >
        {c('Defaults')}
      </Button>
    </div>
    <div class="list">
      {#if reset}
        <em>{c('Defaults')}</em>
      {:else}
        {#each chosen as col, i (i)}
          <div class="row">
            <span>{col}</span>
            <button aria-label={c('Earlier', col)} disabled={i === 0} onclick={() => move(i, -1)}>←</button>
            <button aria-label={c('Later', col)} disabled={i === chosen.length - 1} onclick={() => move(i, 1)}>
              →
            </button>
            <button aria-label={c('RemoveColumn', col)} onclick={() => toggle(col, false)}>×</button>
          </div>
        {:else}
          <em>{c('None')}</em>
        {/each}
      {/if}
    </div>
    <strong>{c('Available')}</strong>
    <SearchField label={c('ColumnSearch')} value={search} onfilter={(v) => (search = v)} />
    <div class="list">
      {#each fields as name (name)}
        <Checkbox checked={chosen.includes(name)} onchange={(value) => toggle(name, value)}>{name}</Checkbox>
      {/each}
    </div>
  </div>
</Dialog>

<style>
  .pick,
  .list {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    min-width: 0;
  }
  .pick {
    width: min(31rem, 72vw);
    overflow-wrap: anywhere;
  }
  .list {
    max-height: 24vh;
    overflow: auto;
    padding: 0.35rem;
    border: 1px solid var(--kit-line);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 0.2rem;
  }
  span {
    margin-right: auto;
  }
  button {
    color: inherit;
    background: var(--kit-control);
    border: 1px solid var(--kit-line);
    border-radius: 3px;
    cursor: pointer;
  }
  button:disabled {
    opacity: 0.4;
    cursor: default;
  }
</style>
