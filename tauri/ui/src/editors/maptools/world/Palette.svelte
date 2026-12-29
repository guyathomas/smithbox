<script lang="ts">
  import { useProject, resource } from '$lib/api'
  import { Button, SearchField, Section, TextField, t } from '$lib/kit'
  import type { Layer, Palette } from '../../../bindings/ed-maptools/world'
  import { integer } from '../lists/actions'

  let {
    area,
    layer,
    data,
    value = $bindable(),
    sampled,
  }: { area: number; layer: Layer; data: Palette; value: number; sampled?: number } = $props()
  const api = useProject()
  let exact = $state(false)
  let filter = $state('')
  const l = (key: string, ...args: unknown[]) => t('MAP_MapInfo_' + key, ...args)
  const results = resource(
    async () => (filter ? api.call('map/world/find', { area, layer, search: filter, exact }) : null),
    {
      outdated: (e) => e.kind === 'doc-changed' && e.project === api.id,
    },
  )
  const rows = $derived(data.entries.filter((r) => r.id !== 255 && (!filter || results.value?.includes(r.id))))
  const shown = $derived(sampled ?? value)
  const entry = $derived(data.entries.find((r) => r.id === shown))
  const name = $derived(shown === 255 ? l('Value_None_Name') : entry?.name || l('Value_No_Row', shown))
</script>

<Section title={l('Value_Header')}>
  <div class="title">{data.param}</div>
  {#if !data.entries.length}<small>{l('No_Param', data.param)}</small>{/if}
  <TextField label={l('Value_Header')} value={String(value)} oncommit={async (v) => (value = integer(v, 0, 255))} />
  <SearchField
    value={filter}
    {exact}
    onfilter={(v, e) => {
      filter = v
      exact = e
    }}
    label={t('MAP_World_FilterRows')}
  />
  <div class="choices">
    <Button primary={value === 255} onclick={() => (value = 255)}>{l('Value_None', 255)}</Button>
    {#each rows as row, i (i)}
      <Button primary={value === row.id} onclick={() => (value = row.id)}>
        <span class="sample" style:background-color={'rgb(' + row.color.join(',') + ')'}></span>
        {row.id}
        {row.name}
      </Button>
    {/each}
  </div>
  <div aria-live="polite">
    <strong>{shown} · {name}</strong>
    {#each entry?.fields ?? [] as field, i (i)}<small>{field}</small>{/each}
  </div>
</Section>

<style>
  .choices {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    max-height: 16rem;
    overflow: auto;
    gap: 2px;
    margin: 4px 0;
  }
  .title,
  small,
  strong {
    display: block;
    overflow-wrap: anywhere;
  }
  .title,
  small {
    color: var(--kit-muted);
    margin: 3px 0;
  }
  .sample {
    display: inline-block;
    height: 0.85rem;
    width: 0.85rem;
    border: 1px solid var(--kit-line);
    vertical-align: middle;
  }
</style>
