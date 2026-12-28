<script lang="ts">
  import { platform, resource } from '$lib/api'
  import { Button, Checkbox, confirm, ErrorPanel, Section, Select, TextField, t } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import type { Source } from '../../../bindings/ed-maptools/prefab'
  import { useMaps, run, isOf } from '../../map/ui/shared.svelte'
  import Options from './Options.svelte'

  const { api, view } = useMaps()
  const settings = liveSettings()
  const l = (key: string, ...args: unknown[]) => t('MAP_Prefab_' + key, ...args)
  let name = $state('')
  let tags = $state('')
  let query = $state('')
  let target = $state<number>()
  let source = $state.raw<Source>()
  let busy = $state(false)
  let result = $state('')
  const library = resource(() => api.startTask('map/prefab/list').done)
  const current = resource(() => api.call('map/prefab/view', view.view), {
    outdated: (e) => isOf(e, api.id, view.view) || (e.kind === 'doc-changed' && e.project === api.id),
  })
  const preview = resource(async () => (source ? api.startTask('map/prefab/inspect', source).done : undefined))
  const data = $derived(preview.value)
  const page = $derived(current.value)
  const config = $derived(settings.value)
  const map = $derived(
    page?.maps.find((m) => m.map === (target ?? page.active)) ?? (target == null ? page?.maps[0] : undefined),
  )
  const tokens = $derived(query.toLowerCase().trim().split(/\s+/))
  const items = $derived(
    (library.value?.items ?? []).filter((item) => {
      const all = [item.name, ...item.tags].join(' ').toLowerCase()
      return tokens.every((t) => all.includes(t))
    }),
  )
  function path(s: Source) {
    return s.kind === 'Library' ? s.file : s.path
  }
  const selected = $derived(
    source && data && path(source) === path(data.item.stamp.source) && source.kind === data.item.stamp.source.kind
      ? data
      : undefined,
  )

  function refresh() {
    library.refresh()
    preview.refresh()
    current.refresh()
  }
  async function choose() {
    const path = await platform.pickFile({
      title: l('Read'),
      place: 'map-prefabs',
      filters: [{ name: 'JSON', extensions: ['json'] }],
    })
    if (path) {
      result = ''
      source = { kind: 'External', path }
    }
  }
  async function save() {
    if (!page || busy) return
    busy = true
    result = ''
    const key = name.trim()
    try {
      const count = await api.startTask('map/prefab/export', { selection: page.selection, name: key, tags }).done
      result = count === 1 ? l('CreatedOne', key) : l('Created', count, key)
      query = ''
      source = { kind: 'Library', file: key + '.json' }
      library.refresh()
    } finally {
      busy = false
    }
  }
  async function place() {
    if (!page || !map || !selected || busy) return
    busy = true
    result = ''
    const destination = map
    try {
      const response = await api.startTask('map/prefab/import', {
        view: view.view,
        instance: page.selection.instance,
        target: destination,
        stamp: selected.item.stamp,
      }).done
      result = response.added === 1 ? l('AddedOne', destination.name) : l('Added', response.added, destination.name)
      if (response.renamed) result += ' ' + l('Renamed', response.renamed)
    } finally {
      busy = false
      current.refresh()
    }
  }
  async function remove() {
    if (!selected || busy || selected.item.stamp.source.kind !== 'Library') return
    const { stamp } = selected.item
    if (
      !(await confirm({
        title: l('Remove'),
        text: l('RemovePrompt', path(stamp.source)),
        accept: l('Remove'),
        cancel: l('Cancel'),
        danger: true,
      }))
    )
      return
    busy = true
    result = ''
    try {
      const backup = await api.startTask('map/prefab/remove', stamp).done
      result = l('Removed', backup)
      source = undefined
      library.refresh()
    } finally {
      busy = false
    }
  }
</script>

{#if current.error}<ErrorPanel error={current.error} onretry={current.refresh} />{/if}
{#if settings.error}<ErrorPanel error={settings.error} />{/if}
{#if result || busy}<p role="status">{busy ? l('Work') : result}</p>{/if}
{#if page && config}
  <Section title={l('Export')} tip={l('LibraryNote')}>
    <div class="stack">
      <span>{page.selection.objects.length === 1 ? l('One') : l('Count', page.selection.objects.length)}</span>
      <TextField label={l('Name')} placeholder={l('Name')} value={name} oncommit={(v) => (name = v)} />
      <TextField label={l('Tags')} placeholder={l('Tags')} value={tags} oncommit={(v) => (tags = v)} />
      <Checkbox
        checked={config.Prefab_IncludeEntityID}
        onchange={(v) => run(settings.change({ Prefab_IncludeEntityID: v }))}
      >
        {l('Keep')}
      </Checkbox>
      <Checkbox
        checked={config.Prefab_IncludeEntityGroupIDs}
        onchange={(v) => run(settings.change({ Prefab_IncludeEntityGroupIDs: v }))}
      >
        {l('KeepGroups')}
      </Checkbox>
      <Button disabled={busy || !page.selection.objects.length} onclick={() => run(save())}>{l('Save')}</Button>
    </div>
  </Section>
  <Section title={l('Library')}>
    <div class="row">
      <Button disabled={busy} onclick={refresh}>{l('Refresh')}</Button>
      <Button disabled={busy} onclick={() => run(choose())}>{l('Read')}</Button>
      {#if library.value?.items.length}
        <Button
          tip={library.value.directory}
          onclick={() => {
            if (library.value) run(platform.openFolder(library.value.directory))
          }}
        >
          {l('Open')}
        </Button>
      {/if}
    </div>
    {#if library.error}
      <ErrorPanel error={library.error} onretry={library.refresh} compact />
    {:else if library.value}
      <input type="search" aria-label={l('Search')} class="kit-input" placeholder={l('Search')} bind:value={query} />
      {#if items.length}
        <select
          size={Math.max(2, Math.min(6, items.length))}
          aria-label={l('Library')}
          disabled={busy}
          onchange={(e) => {
            const item = items.find((i) => path(i.stamp.source) === e.currentTarget.value)
            source = item?.stamp.source
            result = ''
          }}
        >
          {#each items as item (path(item.stamp.source))}
            {const value = $derived(path(item.stamp.source))}
            <option
              {value}
              selected={source?.kind === 'Library' && source.file === value}
              disabled={item.game !== page.game}
              title={item.game !== page.game ? l('OtherGame') : value}
            >
              {item.name}{item.tags.some((s) => s) ? ' · ' + item.tags.join(', ') : ''}
            </option>
          {/each}
        </select>
      {:else}<p>{l('Empty')}</p>{/if}
      {#each library.value.errors as error, i (i)}<p>{error}</p>{/each}
    {/if}
  </Section>
  {#if preview.error}
    <ErrorPanel error={preview.error} onretry={preview.refresh} compact />
  {:else if selected}
    <Section title={selected.item.name}>
      <p>{path(selected.item.stamp.source)}</p>
      <details>
        <summary>{l('Objects', selected.objects.length)}</summary>
        <ul>
          {#each selected.objects as [type, object], i (i)}
            <li>{type} · {object}</li>
          {/each}
        </ul>
      </details>
      {#if selected.item.stamp.source.kind === 'Library'}
        <Button disabled={busy} onclick={() => run(remove())}>{l('Remove')}</Button>
      {/if}
    </Section>
  {:else if !source}<p>{l('Choose')}</p>{/if}
  <Options {settings} game={page.game} />
  {#if page.maps.length}
    <div class="stack">
      <Select
        label={l('Target')}
        text={l('SelectAnother')}
        value={map ? String(map.map) : ''}
        options={page.maps.map((m) => ({ label: m.name, value: String(m.map) }))}
        onselect={(v) => (target = Number(v))}
      />
      <Button
        primary
        disabled={busy || !map || !selected?.objects.length}
        tip={l('ImportedSelection')}
        onclick={() => run(place())}
      >
        {l('Import')}
      </Button>
    </div>
  {:else}
    <p>{l('SelectMap')}</p>
  {/if}
{/if}

<style>
  .row {
    display: flex;
    gap: 0.35rem;
    align-items: center;
    flex-wrap: wrap;
    margin: 0.35rem 0;
  }
  .stack {
    display: grid;
    gap: 0.35rem;
    margin: 0.35rem 0;
    grid-template-columns: minmax(0, 1fr);
  }
  p {
    margin: 0.35rem 0;
    overflow-wrap: anywhere;
  }
  p[role='status'] {
    border-inline-start: 2px solid var(--kit-accent);
    padding: 0.3rem 0.45rem;
    background: var(--kit-input);
  }
  input,
  select {
    width: 100%;
    margin: 0.2rem 0;
  }
  select {
    color: inherit;
    font: inherit;
    background: var(--kit-input);
    border: 1px solid var(--kit-border);
  }
  option {
    padding: 0.25rem;
  }
  details {
    margin: 0.45rem 0;
    overflow-wrap: anywhere;
  }
  summary {
    cursor: pointer;
  }
  ul {
    max-height: 12rem;
    overflow: auto;
    padding-left: 1.3rem;
  }
</style>
