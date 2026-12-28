<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, ErrorPanel, Select, t } from '$lib/kit'
  import type { PlacedBase } from '../../../bindings/ed-map/placement-rules'
  import { run, useMaps } from '../../map/ui/shared.svelte'
  import { groupSites } from './attach'
  import { label } from './shared'
  let {
    base,
    placement,
    show,
    refresh,
  }: {
    base: string
    placement: PlacedBase | undefined
    show: (base: string, variation: number) => void
    refresh: () => void
  } = $props()
  const { api, view } = useMaps()
  const sites = resource(() => api.call('map/pattern-sites', { of: { base } }))
  const choices = $derived(groupSites(sites.value ?? []))
  const s = (key: string, ...args: unknown[]) => t('MAP_SmallBase_' + key, ...args)
  let busy = $state(false)
  async function place(id: string) {
    const choice = choices.find((c) => c.id === id)
    if (!choice || busy) return
    const index = view.view
    busy = true
    try {
      const pattern = [...choice.patterns][0]!
      const map = await api.call('map/pattern', { pattern })
      // The attach ID stored in the lot is different from the Param Editor's unique row ID.
      const point = map.sites.find(
        (s) => s.attachId === choice.attach && s.variation === choice.variation && s.base?.map === base,
      )?.attach
      if (!point) throw new Error(label('MissingPoint', choice.attach))
      const region = point.region ?? (await api.startTask('map/attach-point/find', { row: point.row }).done).region
      if (!region) throw new Error(label('MissingRegion', point.label))
      if (index !== view.view) return
      await api.call('map/small-base/show', { view: index, base, map: region.map, region: region.name })
      if (index === view.view) show(base, choice.variation)
      refresh()
    } finally {
      busy = false
    }
  }
</script>

<div>
  <strong>{base}</strong>
  {#if placement}
    <span>{s('At', placement.region, placement.map)}</span>
    <Button
      tip={s('Reset_TT')}
      disabled={busy}
      onclick={() => run(api.call('map/small-base/reset', { base }).then(refresh))}
    >
      {s('Reset')}
    </Button>
  {/if}
  {#if sites.error}
    <ErrorPanel error={sites.error} onretry={sites.refresh} compact />
  {:else if choices.length}
    <Select
      label={s('Place_At') + ' ' + base}
      disabled={busy}
      value=""
      options={[
        { value: '', label: s('Place_At') },
        ...choices.map((c) => ({ value: c.id, label: s('Attach_Choice', c.attach, c.variation, c.patterns.size) })),
      ]}
      onselect={(id) => run(place(id))}
    />
  {/if}
</div>

<style>
  div {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.3rem;
    margin: 0.35rem 0;
  }
</style>
