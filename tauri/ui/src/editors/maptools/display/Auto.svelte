<script lang="ts">
  import { onDestroy } from 'svelte'
  import { useProject } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, RangeField, Section, Select } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import type { AutoResult, Page, Settings } from '../../../bindings/ed-maptools/display'
  import { l } from './actions'

  let {
    page,
    busy,
    working,
    refresh,
  }: { page: Page; busy: boolean; working: (value: boolean) => void; refresh: () => void } = $props()
  const api = useProject()
  const prefs = settingsOf(['MapEditor_FirstPerson_Assets'])
  let scope = $state('')
  const maps = $derived([
    { value: '', label: l('Auto_All_Maps') },
    ...page.maps.map(([id, label]) => ({ value: String(id), label })),
  ])
  let cfg = $state<Settings>({
    fill: false,
    max_samples: 32,
    eye_height: 2.5,
    include_neighbours: true,
    max_distance: 0,
    alternate: true,
  })
  let progress = $state(0)
  let cancel = $state.raw<() => Promise<void>>()
  let error = $state.raw<unknown>()
  let lines = $state.raw<string[]>([])
  function results(r: AutoResult, fill: boolean) {
    const n = r.counts
    const messages = [fill ? l('Auto_Result_Fill', n.samplers) : l('Auto_Result_Rebuild', n.samplers, n.groups)]
    if (n.merged) messages.push(l('Auto_Result_Merged', n.merged))
    if (n.new_collisions) messages.push(l('Auto_Result_New_Collisions', n.new_collisions, n.groups))
    if (n.grouped) messages.push(l('Auto_Result_Grouped', n.grouped))
    if (n.unseen) messages.push(l('Auto_Result_Unseen', n.unseen))
    if (n.no_floor) messages.push(l('Auto_Result_No_Floor', n.no_floor))
    if (n.borrowed) messages.push(l('Auto_Result_Borrowed', n.borrowed))
    if (r.characters) messages.push(l('Auto_Result_Characters', r.characters))
    if (r.alternate_ignored) messages.push(l('Auto_Result_Alternate_Ignored', r.alternate_ignored))
    if (r.stale_connections.length)
      messages.push(l('Auto_Result_Stale_Connects', r.stale_connections.length, r.stale_connections.join(', ')))
    if (!r.changed) messages.push(l('Auto_Result_Unchanged'))
    return messages
  }
  async function start() {
    if (busy || cancel || !maps.some((m) => m.value === scope)) return
    working(true)
    error = undefined
    progress = 0
    lines = []
    const settings = $state.snapshot(cfg)
    try {
      const task = api.startTask(
        'map/display/auto',
        { stamp: page.stamp, map: scope ? Number(scope) : null, settings },
        { onprogress: (info) => (progress = info.progress ?? 0) },
      )
      cancel = () => task.cancel()
      lines = results(await task.done, settings.fill)
    } catch (e) {
      error = e
    } finally {
      cancel = undefined
      working(false)
      refresh()
    }
  }
  onDestroy(() => {
    if (cancel) void cancel().catch(() => {})
  })
</script>

<p>{l('Auto_Hint')}</p>
<Section title={l('Auto_Maps_Header')} tip={l('Auto_Maps_TT')}>
  <Select label={l('Auto_Maps_Header')} options={maps} value={scope} disabled={busy} onselect={(v) => (scope = v)} />
</Section>
<Section title={l('Auto_Mode_Header')} tip={l('Auto_Mode_TT')}>
  {#each [false, true] as fill (fill)}
    {const key = $derived(fill ? 'Auto_Mode_Fill' : 'Auto_Mode_Rebuild')}
    <Button disabled={busy} primary={cfg.fill === fill} tip={l(key + '_TT')} onclick={() => (cfg.fill = fill)}>
      {l(key)}
    </Button>
  {/each}
</Section>
<Section title={l('Auto_Settings_Header')} tip={l('Auto_Settings_TT')}>
  <label>
    {l('Auto_Samples', cfg.max_samples)}
    <RangeField
      label={l('Auto_Samples', cfg.max_samples)}
      range={{ min: 1, max: 64, step: 1 }}
      value={cfg.max_samples}
      onchange={(v) => (cfg.max_samples = v)}
      bare
    />
  </label>
  <label>
    {l('Auto_Eye_Height', cfg.eye_height)}
    <RangeField
      label={l('Auto_Eye_Height', cfg.eye_height)}
      range={{ min: 0.5, max: 4, step: 0.1 }}
      value={cfg.eye_height}
      onchange={(v) => (cfg.eye_height = v)}
      bare
    />
  </label>
  <label>
    {cfg.max_distance ? l('Auto_Distance', cfg.max_distance) : l('Auto_Distance_None')}
    <RangeField
      label={l('Auto_Distance', cfg.max_distance)}
      range={{ min: 0, max: 1000, step: 1 }}
      value={cfg.max_distance}
      onchange={(v) => (cfg.max_distance = v)}
      bare
    />
  </label>
  <Checkbox
    checked={cfg.include_neighbours}
    tip={l('Auto_Neighbours_TT')}
    onchange={(v) => (cfg.include_neighbours = v)}
  >
    {l('Auto_Neighbours')}
  </Checkbox>
  {#if page.loader}
    <Checkbox checked={cfg.alternate} tip={l('Auto_Alternate_TT')} onchange={(v) => (cfg.alternate = v)}>
      {l('Auto_Alternate')}
    </Checkbox>
  {/if}
  <Checkbox
    checked={!!prefs.values.MapEditor_FirstPerson_Assets}
    tip={l('Auto_Asset_Collision_TT')}
    disabled={busy}
    onchange={(v) => prefs.set({ MapEditor_FirstPerson_Assets: v })}
  >
    {l('Auto_Asset_Collision')}
  </Checkbox>
</Section>
{#if cancel}
  <progress value={progress} max={1}></progress>
  <Button tip={l('Auto_Cancel_TT')} onclick={() => cancel?.().catch((e) => (error = e))}>{l('Auto_Cancel')}</Button>
{:else}
  <Button
    primary
    disabled={busy || !page.maps.length || !maps.some((m) => m.value === scope)}
    tip={l('Auto_Run_TT')}
    onclick={start}
  >
    {l('Auto_Run')}
  </Button>
{/if}
{#if error}<ErrorPanel {error} compact />{/if}
<div role="status">
  {#each lines as message, i (i)}<p>{message}</p>{/each}
</div>

<style>
  label {
    display: grid;
    gap: 0.25rem;
    margin: 0.25rem 0;
  }
  p {
    margin: 0.5rem 0;
    overflow-wrap: anywhere;
  }
</style>
