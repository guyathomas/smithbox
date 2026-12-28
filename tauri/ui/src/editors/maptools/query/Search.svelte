<script lang="ts">
  import { untrack, onDestroy } from 'svelte'
  import { ApiError, type Task } from '$lib/api'
  import { Button, ErrorPanel, SearchField, Section, t } from '$lib/kit'
  import type { MapQuery as Query, MassScope, Matches } from '../../../bindings/ed-maptools/query'
  import { copyText, run, useMaps } from '../../map/ui/shared.svelte'
  import { blank, localRequests, searchText as s, selectHit, sendMass } from './shared.svelte'
  import Filters from './Filters.svelte'
  import Condition from './Condition.svelte'
  import Paging from './Paging.svelte'

  let { global }: { global: boolean } = $props()
  const maps = useMaps()
  const { api, view } = maps
  let scope = $state<MassScope>(untrack(() => (global ? 'AllMaps' : 'LoadedMaps')))
  let query = $state<Query>(blank())
  let matches = $state.raw<Matches>()
  let error = $state.raw<ApiError>()
  let task = $state.raw<Task<Matches>>()
  let message = $state('')
  let filter = $state('')
  let start = $state(0)
  const size = 60
  const hits = $derived(
    (matches?.hits ?? []).filter(
      (hit) => !filter || (hit.map + ' ' + hit.label).toLowerCase().includes(filter.toLowerCase()),
    ),
  )

  function clear() {
    if (task) run(task.cancel())
    task = undefined
    matches = undefined
    message = ''
    error = undefined
    start = 0
    filter = ''
  }
  function change(patch: Partial<Query>) {
    query = { ...query, ...patch }
    run(search())
  }
  async function search() {
    clear()
    const current = api.startTask(
      'map/query/find',
      {
        view: view.view,
        global,
        selectedMap: scope === 'SelectedMap',
        query: $state.snapshot(query),
        limit: 10000,
      },
      {
        onprogress: (info) => {
          if (task === current) message = info.message ?? ''
        },
      },
    )
    task = current
    try {
      const reply = await current.done
      if (task === current) matches = reply
    } catch (e) {
      if (task === current && ApiError.from(e).code !== 'Cancelled') error = ApiError.from(e)
    } finally {
      if (task === current) task = undefined
    }
  }
  $effect(() => {
    const request = !global && localRequests.get(api.id)
    if (!request || !view.current) return
    localRequests.delete(api.id)
    untrack(() => {
      query = request.query
      scope = request.scope
      run(search())
    })
  })
  onDestroy(clear)
</script>

<div class="tool">
  <Filters
    {scope}
    {global}
    {query}
    {change}
    onScope={(v) => {
      scope = v
      run(search())
    }}
  />
  <Condition value={query} {change} />
  <div class="actions">
    {#if task}
      <Button onclick={() => run(task!.cancel())}>{s('Cancel')}</Button>
      <span>{message}</span>
    {:else}
      <Button primary onclick={() => run(search())}>{s('Search')}</Button>
    {/if}
    <Button
      onclick={() => {
        clear()
        query = blank()
      }}
    >
      {s('Clear')}
    </Button>
  </div>
  {#if error}<ErrorPanel {error} onretry={() => run(search())} />{/if}
  {#if matches}
    {#if matches.failed.length}
      <details><summary>{t('MAP_Query_Open_Failed')}</summary>{matches.failed.join('\n')}</details>
    {/if}
    <Section title={s('Results_Header')}>
      {s(matches.truncated ? 'Results_Truncated' : 'Results', matches.hits.length)}
      <SearchField
        label={t('MAP_Query_Filter')}
        value={filter}
        onfilter={(text) => {
          filter = text
          start = 0
        }}
      />
      <div class="actions">
        <Button disabled={!hits.length} onclick={() => copyText(hits.map((h) => h.map + '\t' + h.label).join('\n'))}>
          {s('Copy_Results')}
        </Button>
        <Button disabled={!matches.hits.length} onclick={() => sendMass(api.id, query, scope)}>
          {s('Send_To_Mass_Edit')}
        </Button>
      </div>
      <Paging bind:start count={hits.length} {size} />
      {#each hits.slice(start, start + size) as hit}
        <Button plain onclick={() => run(selectHit(maps, hit))}>
          <span>{hit.map}</span>
          {hit.label}
        </Button>
      {/each}
    </Section>
  {/if}
</div>

<style>
  .tool {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.4rem;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
    align-items: center;
  }
  span {
    color: var(--kit-muted);
  }
  details {
    white-space: pre-line;
  }
</style>
