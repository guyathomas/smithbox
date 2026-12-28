<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, Combo, ErrorPanel, NumberField, Section, Select } from '$lib/kit'
  import type { Grid, MapChoice, Query, Source } from '../../../bindings/ed-maptools/creation'
  import { useMaps, run } from '../../map/ui/shared.svelte'
  import { checked, l, m } from './shared'

  let { map, busy = $bindable(false) }: { map: MapChoice; busy: boolean } = $props()
  const { api } = useMaps()
  let source = $state<Source>('Characters')
  let category = $state('')
  let filter = $state('')
  let exact = $state(false)
  let message = $state('')
  let limit = $state(100)
  let grid = $state<Grid>({ columns: 10, rows: 10, x: 5, z: 5, gap: 10 })
  const query = $derived<Query>({
    target: map.target,
    source,
    category: source === 'Assets' ? category || null : null,
    filter,
    exact,
  })
  const catalog = resource(async () => {
    const request = query
    return { request, result: await api.call('map/create/catalog', request) }
  })
  const data = $derived(catalog.value?.request === query ? catalog.value.result : undefined)
  const items = $derived(data?.matches ?? [])
  const count = $derived(items.length)
  const properties: [keyof Grid, string][] = [
    ['columns', 'Row_Length'],
    ['rows', 'Max_Rows'],
    ['x', 'Column_Spacing'],
    ['z', 'Row_Spacing'],
    ['gap', 'Grid_Gap'],
  ]
  async function create() {
    if (!data || !count || !data.class || busy) return
    const args = { query, grid: $state.snapshot(grid), expected: items.map((v) => [v.id, v.model] as [string, string]) }
    message = ''
    busy = true
    try {
      const ids = await api.startTask('map/create/grid', args).done
      message = ids.length === 1 ? l('DoneOne', map.name) : m('Done', ids.length, map.name)
    } finally {
      busy = false
      catalog.refresh()
    }
  }
</script>

<p>{m('Hint')}</p>
<Section title={m('Source_Header')}>
  <div class="stack">
    <Select
      value={source}
      label={m('Source_Header')}
      disabled={busy}
      options={['Characters', 'Assets'].map((v) => ({ value: v, label: m('Source_' + v) }))}
      onselect={(v) => {
        source = v as Source
        message = ''
        limit = 100
      }}
    />
    {#if source === 'Assets'}
      {#if data?.categories.length}
        <Combo
          value={category}
          text={m('Category_Header')}
          label={m('Category_Header')}
          options={data.categories.map(([v, n]) => ({ value: v, label: v + ' (' + n + ')' }))}
          onselect={(v) => {
            category = v
            limit = 100
          }}
        />
      {:else if data}
        <p>{m('No_Assets')}</p>
      {/if}
    {/if}
    <input
      type="search"
      class="kit-input"
      disabled={busy}
      aria-label={m('Filter_Header')}
      placeholder={l('Match')}
      bind:value={filter}
      oninput={() => (limit = 100)}
    />
    <Checkbox checked={exact} onchange={(v) => (exact = v)}>{l('Exact')}</Checkbox>
    <Button disabled={busy} onclick={catalog.refresh}>{l('Refresh')}</Button>
  </div>
</Section>

{#if catalog.error}<ErrorPanel error={catalog.error} onretry={catalog.refresh} />
{:else if data && !data.class}<p>{m(source === 'Assets' ? 'No_Asset_Part' : 'No_Enemy_Part')}</p>{/if}

<Section title={m('Layout_Header')} tip={m('Layout_Header_TT')}>
  <div class="stack">
    {#each properties as [key, label] (key)}
      <div class="row">
        <span>{m(label)}</span>
        <NumberField
          label={m(label)}
          value={String(grid[key])}
          oncommit={(v) => (grid[key] = checked(v, key === 'columns' || key === 'rows'))}
        />
      </div>
    {/each}
  </div>
  {#if count > 1}
    <p>{m('Layout_Summary', count, grid.columns, grid.rows, Math.ceil(count / (grid.columns * grid.rows)))}</p>
  {/if}
  <div class="stack">
    <Button primary disabled={busy || !data?.class || !count} tip={l('Rows')} onclick={() => run(create())}>
      {busy ? l('Busy') : count === 1 ? l('CreateOne') : m('Create', count)}
    </Button>
    {#if message}<p role="status">{message}</p>{/if}
  </div>
</Section>

<Section title={m('Models_Header', count)}>
  {#if !count}<p>{m('No_Models')}</p>
  {:else}
    <ul>
      {#each items.slice(0, limit) as item (item.id)}
        <li title={item.id}>
          <code>{item.model}</code>{#if item.alias}<span>{item.alias}</span>{/if}
        </li>
      {/each}
    </ul>
    {#if limit < count}
      <Button onclick={() => (limit += 100)}>{l('Count', limit, count)}</Button>
    {/if}
  {/if}
</Section>

<style>
  .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 5.25rem;
    align-items: center;
    gap: 0.35rem;
  }
  .stack {
    display: grid;
    gap: 0.4rem;
    margin-block: 0.35rem;
    grid-template-columns: minmax(0, 1fr);
  }
  p {
    margin: 0.45rem 0;
    overflow-wrap: anywhere;
  }
  ul {
    list-style: none;
    padding: 0;
    max-height: 17rem;
    overflow: auto;
    margin: 0.3rem 0;
  }
  li {
    padding: 0.2rem 0.3rem;
    overflow-wrap: anywhere;
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem 0.55rem;
    align-items: baseline;
  }
  li:nth-child(odd) {
    background: var(--kit-input);
  }
  input {
    width: 100%;
  }
</style>
