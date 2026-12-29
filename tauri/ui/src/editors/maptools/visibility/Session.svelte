<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, RangeField, Section, Select, Tabs } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import type { Preview, PreviewInfo, Summary, Variation } from '../../../bindings/ed-maptools/visibility'
  import { run, useMaps } from '../../map/ui/shared.svelte'
  import Toggle from '../transform/Toggle.svelte'
  import Patterns from './Patterns.svelte'
  import Variations from './Variations.svelte'
  import { changed, label, session as s, title } from './shared'
  const { api, view } = useMaps()
  const config = liveSettings()
  const page = resource(() => api.call('map/visibility/session', view.view), {
    outdated: (event) => changed(event, api, view.view),
  })
  const data = $derived(page.value)
  const tabs = $derived(['Preview', 'Patterns', 'Parts'].map((id) => ({ id, label: label(id) })))
  let tab = $state('Preview')
  const counts = $derived(
    (data?.maps ?? []).reduce((sum, m) => ({ total: sum.total + m.total, absent: sum.absent + m.absent }), {
      total: 0,
      absent: 0,
    }),
  )
  const maps = $derived(
    (data?.maps ?? []).filter((m) => m.variations.length).sort((a, b) => a.map.localeCompare(b.map)),
  )
  let pending = $state.raw<{ instance: number; options: Preview }>()
  const options = $derived(pending?.instance === data?.instance ? (pending?.options ?? data?.options) : data?.options)
  const roll = () => Math.floor(Math.random() * 100)
  const choice = ({ value, parts, lots }: Variation) => ({
    value: String(value),
    label: lots === null ? s('Value', value, parts) : s('Value_Lots', value, parts, lots),
  })
  function choices(m: Summary) {
    return [{ value: '', label: s('Any') }, ...m.variations.map(choice)]
  }
  function pick(map: string, value: string) {
    const variations = { ...options?.variations }
    if (!value) delete variations[map]
    else variations[map] = Number(value)
    update({ variations })
  }
  function update(patch: Partial<Preview>) {
    if (!data || !options) return
    const next = { instance: data.instance, options: { ...options, ...patch } }
    pending = next
    run(save(view.view, next))
  }
  async function save(index: number, next: Pick<PreviewInfo, 'instance' | 'options'>) {
    try {
      await api.call('map/visibility/preview', { view: index, ...next })
    } finally {
      if (pending === next) pending = undefined
      if (view.view === index) page.refresh()
    }
  }
</script>

<div class="tool">
  <Tabs {tabs} label={title('Session_Preview')} selected={tab} onselect={(id) => (tab = id)} />
  {#if page.error}
    <ErrorPanel error={page.error} onretry={page.refresh} compact />
  {:else if data && options}
    {#if tab === 'Patterns'}
      <Patterns {options} bases={data.bases} {config} {update} />
    {:else if tab === 'Parts'}
      <Variations {data} />
    {:else}
      <Checkbox checked={options.enabled} tip={s('Enable_TT')} onchange={(enabled) => update({ enabled })}>
        {s('Enable')}
      </Checkbox>
      <Toggle {config} field="MapEditor_SessionPreview_Ghost" label={s('Ghost')} />
      {#if options.enabled}
        <span role="status">{s('Status', counts.absent, counts.total)}</span>
      {:else}
        <p>{s('Intro')}</p>
      {/if}
      <Section title={s('Random_Header')} tip={s('Random_Header_TT')}>
        {#if data.random}
          <Checkbox
            checked={options.slot !== null}
            tip={s('Fixed_Slot_TT')}
            onchange={(on) => update({ slot: on ? roll() : null })}
          >
            {s('Fixed_Slot')}
          </Checkbox>
          {#if options.slot !== null}
            <div class="slot">
              <span>{s('Slot')}</span>
              <RangeField
                bare
                range={{ min: 0, max: 99, step: 1, perUnit: 1 }}
                value={options.slot}
                onchange={(slot) => update({ slot })}
                label={s('Slot')}
              />
              <Button tip={s('Roll_TT')} onclick={() => update({ slot: roll() })}>{s('Roll')}</Button>
            </div>
          {/if}
        {:else}<p>{s('No_RandomAppear')}</p>{/if}
      </Section>
      <Section title={s('Maps_Header')} tip={s('Maps_Header_TT')}>
        {#if maps.length}
          <div class="table">
            <strong>{s('Column_Map')}</strong><strong>{s('Column_Variation')}</strong><strong>
              {s('Column_Placed')}
            </strong>
            {#each maps as m (m.map)}
              <span>{m.map}</span>
              <Select
                label={m.map + ' ' + s('Column_Variation')}
                value={String(options.variations[m.map] ?? '')}
                options={choices(m)}
                onselect={(v) => pick(m.map, v)}
              />
              <span>{options.enabled ? `${m.total - m.absent} / ${m.total}` : m.total}</span>
            {/each}
          </div>
        {:else}
          <p>{s('No_Variations')}</p>
        {/if}
      </Section>
      <Button tip={s('Refresh_TT')} onclick={page.refresh}>{s('Refresh')}</Button>
    {/if}
  {/if}
</div>

<style>
  .tool {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.5rem;
  }
  p {
    margin: 0.2rem 0;
    line-height: 1.45;
  }
  .slot,
  .table {
    display: grid;
    grid-template-columns: max-content minmax(7rem, 1fr) max-content;
    align-items: center;
    gap: 0.35rem;
    overflow: auto;
  }
  .slot {
    margin-top: 0.4rem;
  }
</style>
