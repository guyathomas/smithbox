<script lang="ts">
  import { untrack } from 'svelte'
  import { resource } from '$lib/api'
  import { Checkbox, EmptyState, ErrorPanel, SearchField, t } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import type { DataClass } from '../../../bindings/ed-map/data'
  import { useMaps } from '../ui/shared.svelte'
  import { caption as c, changed } from './table'
  import Entries from './Entries.svelte'
  import Overview from './Overview.svelte'

  const { api, view, shared } = useMaps()
  const settings = settingsOf([
    'MapDataEditor_EntryView_Follow_Selection',
    'MapDataEditor_CategoryView_Display_Empty_Base_Categories',
    'MapDataEditor_CategoryView_Display_Empty_Sub_Categories',
  ])
  const info = resource(() => api.call('map/data/info', { view: view.view }), {
    outdated: (event) => changed(event, api.id, view.view),
  })
  const data = $derived(info.value)
  const follow = $derived(settings.values.MapDataEditor_EntryView_Follow_Selection ?? true)
  let wanted = $state.raw<DataClass>()
  let categoryText = $state('')
  let exactCategory = $state(false)
  const groups = $derived.by(() => {
    const text = categoryText.trim().toLocaleLowerCase()
    const matches = (name: string) =>
      exactCategory ? name.toLocaleLowerCase() === text : name.toLocaleLowerCase().includes(text)
    return (data?.groups ?? []).flatMap((group) => {
      const label = c(group.kind === 'Models' ? 'ModelsTab' : group.kind)
      if (!text || matches(label) || matches(group.kind)) return [{ ...group, label }]
      const types = group.types.filter((type) => matches(type.name))
      return types.length ? [{ ...group, types, label }] : []
    })
  })
  let focus = $state<number | null>(null)
  const active = $derived(
    data?.groups.find((group) => group.kind === wanted?.kind)?.types.find((type) => type.name === wanted?.name),
  )
  let key = ''
  let lastMap: number | undefined

  $effect(() => {
    if (data?.needsVanilla) shared.prepareVanilla(api, data.map)
  })
  // A manual tab choice lasts until the selection changes. Other events can invalidate the
  // data too, including the comparison completing while the user is changing columns.
  $effect(() => {
    if (data?.map !== lastMap) {
      lastMap = data?.map
      wanted = undefined
      focus = null
    }
    const next = [data?.map, follow, ...(data?.selected ?? [])].join('/')
    if (key === next) return
    key = next
    if (follow && data?.follow) {
      // A filter left over from browsing can hide the externally selected object’s category.
      categoryText = ''
      const previous = untrack(() => wanted)
      if (data.follow.kind !== previous?.kind || data.follow.name !== previous.name) wanted = data.follow
      focus = data.selected.at(-1) ?? null
    } else focus = null
  })
  function step(event: KeyboardEvent) {
    const delta = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0
    if (!delta || event.altKey || event.ctrlKey || event.metaKey) return
    const current = event.currentTarget as HTMLButtonElement
    const choices = [...current.closest('nav')!.querySelectorAll<HTMLButtonElement>('button[aria-pressed]')]
    const next = choices[choices.indexOf(current) + delta]
    if (!next) return
    event.preventDefault()
    next.focus()
    next.click()
  }
  function choose(next?: DataClass) {
    wanted = next
    focus = null
  }
</script>

{#if info.error}
  <ErrorPanel error={info.error} onretry={info.refresh} />
{:else if data}
  <div class="data">
    <header>
      <strong>{data.name}</strong>
      <span>{data.alias}</span>
      <Checkbox checked={follow} onchange={(v) => settings.set({ MapDataEditor_EntryView_Follow_Selection: v })}>
        {c('Follow')}
      </Checkbox>
      <Checkbox
        checked={settings.values.MapDataEditor_CategoryView_Display_Empty_Base_Categories ?? false}
        onchange={(v) => settings.set({ MapDataEditor_CategoryView_Display_Empty_Base_Categories: v })}
      >
        {c('ShowEmpty')}
      </Checkbox>
      <Checkbox
        checked={settings.values.MapDataEditor_CategoryView_Display_Empty_Sub_Categories ?? false}
        onchange={(v) => settings.set({ MapDataEditor_CategoryView_Display_Empty_Sub_Categories: v })}
      >
        {c('ShowSub')}
      </Checkbox>
    </header>
    <nav aria-label={c('Categories')}>
      <SearchField
        label={c('FindCategory')}
        value={categoryText}
        exact={exactCategory}
        onfilter={(text, exact) => {
          categoryText = text
          exactCategory = exact
        }}
      />
      <button aria-pressed={!active} onkeydown={step} onclick={() => choose()}>{c('Overview')}</button>
      {#each groups as group (group.kind)}
        <h3>{group.label}<span>{group.count.toLocaleString()}</span></h3>
        {#each group.types as type (type.name)}
          <button
            aria-pressed={wanted?.name === type.name && wanted.kind === group.kind}
            onkeydown={step}
            onclick={() => choose({ kind: group.kind, name: type.name })}
          >
            <span class="name">{type.name}</span><span>{type.count.toLocaleString()}</span>
          </button>
        {/each}
      {/each}
    </nav>
    <main aria-label={t('MAP_Window_Map_Data')}>
      {#if active && wanted}
        {#key [data.map, wanted.kind, wanted.name].join('/')}
          <Entries map={data.map} type={wanted} create={active.create} {focus} />
        {/key}
      {:else}
        {#key data.map}
          <Overview {data} />
        {/key}
      {/if}
    </main>
  </div>
{:else}
  <EmptyState title={c(info.loading ? 'Loading' : 'NoMap')} />
{/if}

<style>
  .data {
    height: 100%;
    min-height: 0;
    display: grid;
    grid-template-columns: clamp(7.5rem, 24%, 14rem) minmax(0, 1fr);
    grid-template-rows: auto minmax(0, 1fr);
  }
  header {
    grid-column: 1/-1;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.5rem;
    padding: 0.4rem;
    border-bottom: 1px solid var(--kit-line);
  }
  header span {
    margin-right: auto;
    color: var(--kit-muted);
  }
  nav {
    overflow: auto;
    border-right: 1px solid var(--kit-line);
    padding: 0.25rem;
  }
  main {
    min-width: 0;
    min-height: 0;
    overflow: auto;
  }
  button,
  h3 {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.3rem;
    width: 100%;
    min-height: var(--kit-row);
    font: inherit;
    padding: 0.25rem 0.4rem;
    text-align: left;
    border: 0;
    color: inherit;
    background: none;
  }
  h3 {
    margin: 0.45rem 0 0;
    font-weight: 600;
    border-bottom: 1px solid var(--kit-line);
  }
  button {
    cursor: pointer;
    border-radius: 3px;
  }
  button:hover {
    background: var(--kit-faint);
  }
  button[aria-pressed='true'] {
    background: color-mix(in srgb, var(--kit-accent) 22%, transparent);
    color: var(--kit-text);
  }
  nav span:last-child {
    color: var(--kit-muted);
    font-variant-numeric: tabular-nums;
  }
  .name {
    overflow-wrap: anywhere;
  }
</style>
