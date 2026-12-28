<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Combo, ErrorPanel, Section, Select } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import type { MapChoice } from '../../../bindings/ed-maptools/creation'
  import { useMaps, run } from '../../map/ui/shared.svelte'
  import { l } from './shared'

  let { map, busy = $bindable(false) }: { map: MapChoice; busy: boolean } = $props()
  const { api } = useMaps()
  const targets = resource(() => api.call('map/create/targets', map.target))
  const config = liveSettings()
  // CreateAction restores these four flags in order. Map-specific file types have no saved flag.
  const saved = $derived.by(() => {
    const settings = config.value
    if (settings?.Toolbar_Create_Light) return 'Light'
    if (settings?.Toolbar_Create_Region) return 'Region'
    if (settings?.Toolbar_Create_Event) return 'Event'
    return 'Part'
  })
  let local = $state<string>()
  let subtype = $state('')
  let message = $state('')
  const all = $derived(targets.value ?? [])
  const kinds = $derived([...new Set(all.map((item) => item.kind))])
  const kind = $derived(kinds.find((k) => k === (local ?? saved)) ?? kinds[0] ?? '')
  function choose(value: string) {
    subtype = ''
    message = ''
    if (!['Part', 'Region', 'Event', 'Light'].includes(value)) {
      local = value
      return
    }
    local = undefined
    return config.change({
      Toolbar_Create_Part: value === 'Part',
      Toolbar_Create_Region: value === 'Region',
      Toolbar_Create_Event: value === 'Event',
      Toolbar_Create_Light: value === 'Light',
    })
  }
  const items = $derived(all.filter((item) => item.kind === kind))
  const choices = $derived(
    items.map((item) => ({
      label: item.file ? item.class + ' · ' + item.file : item.class,
      value: JSON.stringify([item.class, item.parent]),
      item,
    })),
  )
  const selected = $derived(choices.find((v) => v.value === subtype) ?? choices[0])
  async function create() {
    if (busy || !selected) return
    busy = true
    message = ''
    const destination = selected.item
    try {
      await api.call('map/create/blank', { target: map.target, destination })
      message = l('Added', destination.class, map.name)
    } finally {
      busy = false
      targets.refresh()
    }
  }
</script>

{#if config.error}
  <ErrorPanel error={config.error} compact />
{:else if targets.error}
  <ErrorPanel error={targets.error} onretry={targets.refresh} />
{:else if all.length && config.value}
  <Section title={l('Category')}>
    <div class="stack">
      <Select
        value={kind}
        label={l('Type')}
        options={kinds.map((value) => ({ value, label: value }))}
        onselect={choose}
      />
      {#if selected}
        <Combo
          label={l('Subtype')}
          options={choices}
          value={selected.value}
          onselect={(v) => (subtype = v)}
          tip={l('Where')}
        />
        {#if selected.item.file}<span>{selected.item.file}</span>{/if}
        <Button primary disabled={busy} onclick={() => run(create())}>{l('Add', selected.item.class)}</Button>
      {/if}
      {#if message}<p role="status">{message}</p>{/if}
    </div>
  </Section>
{/if}

<style>
  .stack {
    display: grid;
    gap: 0.5rem;
    grid-template-columns: minmax(0, 1fr);
    margin-block: 0.35rem;
  }
  span,
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
