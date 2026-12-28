<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Combo, ErrorPanel, Section, Select } from '$lib/kit'
  import type { MapChoice } from '../../../bindings/ed-maptools/creation'
  import { useMaps, run } from '../../map/ui/shared.svelte'
  import { l } from './shared'

  let { map, busy = $bindable(false) }: { map: MapChoice; busy: boolean } = $props()
  const { api } = useMaps()
  const targets = resource(() => api.call('map/create/targets', map.target))
  let kind = $state('Part')
  let subtype = $state('')
  let message = $state('')
  const all = $derived(targets.value ?? [])
  const kinds = $derived([...new Set(all.map((item) => item.kind))])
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

{#if targets.error}
  <ErrorPanel error={targets.error} onretry={targets.refresh} />
{:else if all.length}
  <Section title={l('Category')}>
    <div class="stack">
      <Select
        value={kind}
        label={l('Type')}
        options={kinds.map((value) => ({ value, label: value }))}
        onselect={(v) => {
          kind = v
          subtype = ''
          message = ''
        }}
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
