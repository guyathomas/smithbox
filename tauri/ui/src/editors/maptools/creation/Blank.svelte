<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Combo, ErrorPanel, Section, Select } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import { keyText } from '$lib/shell'
  import type { EntityKind, MapChoice } from '../../../bindings/ed-maptools/creation'
  import { useMaps, run } from '../../map/ui/shared.svelte'
  import { categories, createKey, type Creation } from './actions.svelte'
  import { l } from './shared'

  let { map, action }: { map: MapChoice; action: Creation } = $props()
  const { api } = useMaps()
  const targets = resource(async () => {
    const target = map.target
    return { target, items: await api.call('map/create/targets', target) }
  })
  const config = liveSettings()
  let message = $state('')
  const all = $derived(targets.value?.target === map.target ? targets.value.items : undefined)
  const kind = $derived(action.kind(map, config.value))
  const kinds = $derived([...new Set([...categories, ...(all ?? []).map((item) => item.kind), kind])])
  const { options, selected } = $derived(action.destinations(map, all ?? [], kind))
  // The named button can create the first subtype in one click. A shortcut needs a deliberate choice.
  const button = $derived(selected ?? (kind !== 'Light' && !action.chosen[kind] ? options[0] : undefined))
  const shortcut = $derived(keyText(createKey))
  async function choose(value: string) {
    const next = kinds.find((one) => one === value)
    if (!next || action.busy) return
    message = ''
    if (!categories.some((one) => one === next)) {
      action.local = { map: map.target.map, kind: next }
      return
    }
    const owner = action
    owner.busy = true
    try {
      await config.change({
        Toolbar_Create_Part: next === 'Part',
        Toolbar_Create_Region: next === 'Region',
        Toolbar_Create_Event: next === 'Event',
        Toolbar_Create_Light: next === 'Light',
      })
      owner.local = undefined
    } finally {
      owner.busy = false
    }
  }
  function pick(value: string, category: EntityKind) {
    if (action.busy || kind !== category || !options.some((option) => option.value === value)) return
    message = ''
    action.chosen[kind] = value
  }
  async function create() {
    if (action.busy || !button) return
    const owner = action
    owner.busy = true
    message = ''
    const { item: destination, value } = button
    const { target, name } = map
    try {
      await api.call('map/create/blank', { target, destination })
      if (destination.kind !== 'Light') owner.chosen[destination.kind] = value
      message = l('Added', destination.class, name)
    } finally {
      owner.busy = false
      targets.refresh()
    }
  }
</script>

{#if config.error}
  <ErrorPanel error={config.error} compact />
{:else if targets.error}
  <ErrorPanel error={targets.error} onretry={targets.refresh} />
{:else if all && config.value}
  <Section title={l('Category')}>
    <div class="stack">
      <Select
        value={kind}
        label={l('Type')}
        options={kinds.map((value) => ({ value, label: value }))}
        disabled={action.busy}
        onselect={choose}
      />
      {#if options.length}
        <Combo
          label={l('Subtype')}
          {options}
          placeholder={l('Choose')}
          value={selected?.value ?? ''}
          target={kind}
          disabled={action.busy}
          onselect={pick}
          tip={l('Where')}
        />
        {#if button}
          {#if button.item.file}<span>{button.item.file}</span>{/if}
          <Button primary disabled={action.busy} onclick={() => run(create())}>{l('Add', button.item.class)}</Button>
          {#if shortcut}<p>{l(selected ? 'Shortcut' : 'EnableShortcut', shortcut)}</p>{/if}
        {:else}<p>{l(kind === 'Light' ? 'ChooseBtl' : 'ChooseSubtype')}</p>{/if}
      {:else}
        <p>{l(kind === 'Light' ? 'NoBtl' : 'Unavailable')}</p>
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
