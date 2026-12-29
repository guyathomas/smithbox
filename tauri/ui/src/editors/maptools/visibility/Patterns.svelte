<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, ErrorPanel, Rows, SearchField, Section, Select, t } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import type { Preview } from '../../../bindings/ed-maptools/visibility'
  import { run, useMaps } from '../../map/ui/shared.svelte'
  import Toggle from '../transform/Toggle.svelte'
  import Base from './Base.svelte'
  import { changed, label, session } from './shared'
  let {
    options,
    bases,
    config,
    update,
  }: { options: Preview; bases: string[]; config: LiveSettings; update: (patch: Partial<Preview>) => void } = $props()
  const { api, view, shared } = useMaps()
  const pattern = $derived(options.pattern)
  const filters = { outdated: (event: import('$lib/api').Event) => changed(event, api, view.view) }
  const list = resource(() => api.call('map/patterns'))
  const detail = resource(() => (pattern === null ? Promise.resolve(null) : api.call('map/pattern', { pattern })))
  const sites = resource(
    () => (pattern === null ? Promise.resolve([]) : api.call('map/visibility/sites', { pattern, view: view.view })),
    filters,
  )
  const placed = resource(() => api.call('map/small-bases'), filters)
  const all = $derived([...new Set([...bases, ...(placed.value ?? []).map((b) => b.base)])].sort())
  const loaded = $derived(sites.value ?? [])
  const p = (key: string, ...args: unknown[]) => t('MAP_Pattern_' + key, ...args)
  let filter = $state('')
  let status = $state('')
  let busy = $state(false)
  const choices = $derived(
    (list.value?.patterns ?? []).filter(
      (entry) =>
        entry.id === pattern || `${entry.id} ${entry.name}`.toLowerCase().includes(filter.trim().toLowerCase()),
    ),
  )
  async function place() {
    if (pattern === null || busy) return
    busy = true
    try {
      const result = await api.call('map/visibility/place', { view: view.view, pattern })
      status = [label('Placed', result.count), ...result.repeated.map((name) => p('Base_Twice', name))].join(' ')
      placed.refresh()
    } finally {
      busy = false
    }
  }
  function refresh() {
    list.refresh()
    sites.refresh()
    placed.refresh()
    detail.refresh()
    status = ''
  }
  function show(base: string, variation: number) {
    update({ enabled: true, variations: { ...options.variations, [base]: variation } })
  }
</script>

<Section title={p('Header')} tip={p('Header_TT')}>
  <div class="grid">
    {#if list.error}<ErrorPanel error={list.error} onretry={list.refresh} compact />
    {:else if list.value?.patterns.length}
      <SearchField
        value={filter}
        label={label('Search')}
        placeholder={label('Search')}
        onfilter={(q) => (filter = q)}
      />
      <Select
        label={p('Header')}
        disabled={busy}
        value={String(pattern ?? '')}
        options={[
          { value: '', label: p('None') },
          ...choices.map((r) => ({ label: `${r.id} ${r.name}`.trim(), value: String(r.id) })),
        ]}
        onselect={(id) => {
          status = ''
          update({ pattern: id ? Number(id) : null })
        }}
      />
      {#if pattern !== null}
        <Toggle {config} field="MapEditor_SessionPreview_Pattern_Labels" label={p('Show_Labels')} />
        {#if detail.error}<ErrorPanel error={detail.error} onretry={detail.refresh} compact />
        {:else if detail.value}
          {#if detail.value.shiftingEarth}<span>
              {t('PARAM_MapPattern_Shifting_Earth', detail.value.shiftingEarth)}
            </span>{/if}
          <span>{p('Labelled', loaded.length, detail.value.sites.length)}</span>
        {/if}
        {#if sites.error}<ErrorPanel error={sites.error} onretry={sites.refresh} compact />
        {:else if loaded.length}
          <div class="sites">
            <Rows count={loaded.length} rowHeight={2.35}>
              {#snippet row(i)}
                {#if loaded[i]}
                  <Button
                    plain
                    tip={loaded[i].region}
                    onclick={() => run(shared.select(api, view.view, loaded[i]!.object))}
                  >
                    {loaded[i].map} · {p(
                      'Label',
                      loaded[i].base ?? '',
                      loaded[i].alias ? ' ' + loaded[i].alias : '',
                      loaded[i].variation,
                    )}
                  </Button>
                {/if}
              {/snippet}
            </Rows>
          </div>
          <Button
            disabled={busy || !loaded.some((s) => s.base)}
            tip={p('Place_Loaded_TT')}
            onclick={() => run(place())}
          >
            {p('Place_Loaded')}
          </Button>
        {/if}
        {#if status}<span role="status">{status}</span>{/if}
      {/if}
    {:else if !list.loading}<p>{label('NoPatterns')}</p>{/if}
    <Button tip={p('Refresh_TT')} onclick={refresh}>{session('Refresh')}</Button>
  </div>
</Section>
{#if placed.error}<ErrorPanel error={placed.error} onretry={placed.refresh} compact />
{:else if all.length}
  <Section title={t('MAP_SmallBase_InPlace_Header')} tip={t('MAP_SmallBase_InPlace_Header_TT')}>
    {#each all as base (base)}
      <Base {base} placement={placed.value?.find((b) => b.base === base)} {show} refresh={placed.refresh} />
    {/each}
  </Section>
{/if}

<style>
  .grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.4rem;
  }
  .sites {
    display: grid;
    height: 12rem;
    grid-template: minmax(0, 1fr) / minmax(0, 1fr);
  }
  p {
    margin: 0.3rem 0;
  }
</style>
