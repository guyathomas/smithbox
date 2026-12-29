<script lang="ts">
  import { onMount } from 'svelte'
  import { resource } from '$lib/api'
  import { Button, Checkbox, Combo, ErrorPanel, NumberField, Section, Select } from '$lib/kit'
  import { PropertyGrid } from '$lib/props'
  import type { EntityKind, MapChoice, PointCommand, PointOptions } from '../../../bindings/ed-maptools/creation'
  import { useMaps, run, isOf } from '../../map/ui/shared.svelte'
  import { checked, l, pt } from './shared'
  import Angles from './Angles.svelte'

  let { map, busy = $bindable(false) }: { map: MapChoice; busy: boolean } = $props()
  const { api, view } = useMaps()
  const source = resource(() => api.call('map/create/template-status', view.view), {
    outdated: (e) => isOf(e, api.id, view.view) || (e.kind === 'doc-changed' && e.project === api.id),
  })
  const data = $derived(source.value?.map === map.target.map ? source.value : undefined)
  const kind = $derived(data?.kind ?? 'Part')
  function subtypes(k: EntityKind) {
    return k === 'Part' ? map.parts : map.regions
  }
  const placement = $derived(data?.placement)
  const steps = resource(async () => (data ? api.call('edit/steps', data.history) : undefined), {
    outdated: (event) =>
      event.kind === 'view-changed' &&
      event.editor === 'map' &&
      event.view === data?.history.view &&
      event.project === api.id,
  })
  const axes = ['X', 'Y', 'Z']
  let open = $state<string[]>([])
  let active = true
  let owned: number | undefined
  let query = $state('')
  let exact = $state(false)

  function filter(text: string, match: boolean) {
    query = text
    exact = match
    if (owned !== undefined)
      run(api.call('map/create/filter', { view: view.view, id: owned, query: text, exact: match }))
  }

  async function change(work: () => Promise<unknown>) {
    if (busy) return
    busy = true
    try {
      await work()
    } finally {
      busy = false
      if (active) source.refresh()
    }
  }

  async function prepare(type: EntityKind, subtype?: string, copy: number | null = null) {
    const values = subtypes(type)
    const cls = subtype ?? (type === 'Part' && values.includes('Enemy') ? 'Enemy' : values[0])
    if (!cls) return
    const target = map.target
    await change(async () => {
      const id = await api.call('map/create/template', { target, kind: type, class: cls, copy })
      if (active) owned = id
      else await api.call('map/create/hide', { view: target.view, id })
    })
    open = []
  }

  onMount(() => {
    run(prepare('Part'))
    const id = view.view
    return () => {
      active = false
      if (owned !== undefined) run(api.call('map/create/hide', { view: id, id: owned }))
    }
  })

  function send(action: PointCommand) {
    if (!data) return Promise.resolve()
    const request = { target: map.target, id: data.id, revision: data.placement.revision, action }
    return change(() => api.call('map/create/point', request))
  }
  function configure(options: Partial<PointOptions>) {
    if (!placement) return Promise.resolve()
    return send({ kind: 'Configure', options: { ...placement.options, ...options } })
  }
  function at(i: number, value: string) {
    const point: [number, number, number] = placement?.point ? [...placement.point] : [0, 0, 0]
    point[i] = checked(value)
    return send({ kind: 'At', point })
  }

  async function shape(name: string, id: number) {
    await change(() => api.call('map/create/shape', { view: view.view, id, shape: name }))
  }
  function history(redo: boolean) {
    const current = data
    if (current) run(change(() => api.call(redo ? 'edit/redo' : 'edit/undo', current.history)))
  }
</script>

{#if source.error}<ErrorPanel error={source.error} onretry={source.refresh} />{/if}
<p>{pt('Hint')}</p>
<div class="stack">
  <Select
    label={pt('Base_Type_Header')}
    value={kind}
    disabled={busy}
    options={['Part', 'Region'].map((value) => ({ value, label: pt('Base_Type_' + value) }))}
    onselect={(v) => prepare(v as EntityKind)}
  />
  <Combo
    label={pt('Sub_Type_Header')}
    value={data?.class ?? ''}
    disabled={busy}
    options={subtypes(kind).map((value) => ({ value, label: value }))}
    onselect={(v) => prepare(kind, v)}
  />
</div>

{#if data && placement}
  <Section title={pt('Placement_Header')}>
    <div class="stack">
      <div class="height">
        <span>{l('Height')}</span>
        <NumberField
          label={l('Height')}
          value={String(placement.options.height)}
          oncommit={(v) => configure({ height: checked(v) })}
        />
      </div>
      <Checkbox checked={placement.options.keep} onchange={(keep) => run(configure({ keep }))}>
        {pt('Keep_Placing')}
      </Checkbox>
      <Checkbox checked={placement.options.auto_name} onchange={(auto_name) => run(configure({ auto_name }))}>
        {pt('Auto_Name')}
      </Checkbox>
      <Angles angles={placement.options.angles} {configure} />
    </div>
  </Section>
  <Section title={pt('Point_Header')}>
    <div class="stack">
      <div class="buttons">
        {#if placement.armed}
          <Button disabled={busy} onclick={() => run(send({ kind: 'Cancel' }))}>{pt('Cancel')}</Button>
        {:else}
          <Button disabled={busy} onclick={() => run(send({ kind: 'Arm' }))}>{pt('Place')}</Button>
        {/if}
        <Button disabled={busy} onclick={() => run(send({ kind: 'Orb' }))}>{l('Orb')}</Button>
      </div>
      {#if placement.armed}
        <p>{pt(placement.point ? 'Status_Confirm' : 'Status_Place')}</p>
      {/if}
      {#if placement.missed}<p role="status">{pt('Status_Nothing_Hit')}</p>{/if}
      {#if placement.error}<p role="alert">{placement.error}</p>{/if}
      <span>{l('Position')}</span>
      <div class="xyz">
        {#each axes as axis, i (axis)}
          <div>
            {axis}
            <NumberField label={l('Axis', axis)} value={String(placement.point?.[i] ?? 0)} oncommit={(v) => at(i, v)} />
          </div>
        {/each}
      </div>
      <div class="buttons">
        {#if placement.point}
          <Button primary disabled={busy} onclick={() => run(send({ kind: 'Place' }))}>{pt('Create')}</Button>
          <Button disabled={busy} onclick={() => run(send({ kind: 'Clear' }))}>{l('Clear')}</Button>
        {:else}
          <Button disabled={busy} onclick={() => run(send({ kind: 'At', point: [0, 0, 0] }))}>{l('Manual')}</Button>
        {/if}
      </div>
      {#if placement.last}<p role="status">{pt('Status_Created', placement.last, map.name)}</p>{/if}
    </div>
  </Section>
  <Section title={pt('Properties_Header', data.class)} tip={l('Status')}>
    <div class="stack">
      <div class="buttons">
        <Button disabled={busy} onclick={() => run(prepare(kind, data?.class))}>{pt('Reset')}</Button>
        <Button
          disabled={busy || data.selection === null}
          tip={l('Copy')}
          onclick={() => run(prepare(kind, data?.class, data?.selection))}
        >
          {pt('From_Selection')}
        </Button>
      </div>
      {#if data.shape}
        <Select
          label={l('Shape')}
          value={data.shape}
          options={data.shapes.map((value) => ({ value, label: value }))}
          target={data.id}
          disabled={busy}
          onselect={shape}
        />
      {/if}
      <div class="buttons">
        <Button disabled={busy || !steps.value?.undo.length} onclick={() => history(false)}>{l('Undo')}</Button>
        <Button disabled={busy || !steps.value?.redo.length} onclick={() => history(true)}>{l('Redo')}</Button>
      </div>
      <input
        type="search"
        class="kit-input"
        value={query}
        aria-label={l('FieldFilter')}
        placeholder={l('FieldFilter')}
        oninput={(event) => filter(event.currentTarget.value, exact)}
      />
      <Checkbox checked={exact} onchange={(v) => filter(query, v)}>{l('Exact')}</Checkbox>
      <div class="template">
        {#key data.id}
          <PropertyGrid
            target={{ source: 'map/template', objects: [data.id], view: view.view }}
            history={data.history}
            label={l('Template')}
            bind:open
            outdated={(e) =>
              e.kind === 'view-changed' && e.project === api.id && e.editor === 'map' && e.view === data?.history.view}
          />
        {/key}
      </div>
    </div>
  </Section>
{:else if !busy}
  <p>{pt('No_Type')}</p>
{/if}

<style>
  .stack {
    display: grid;
    gap: 0.45rem;
    margin-block: 0.4rem;
    grid-template-columns: minmax(0, 1fr);
  }
  .height {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 5.5rem;
    align-items: center;
    gap: 0.35rem;
  }
  .buttons {
    display: flex;
    gap: 0.4rem;
    align-items: center;
    flex-wrap: wrap;
  }
  .xyz {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.35rem;
  }
  .xyz div {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    align-items: center;
    gap: 0.15rem;
  }
  p {
    margin: 0.3rem 0;
    overflow-wrap: anywhere;
  }
  [role='status'] {
    border-inline-start: 2px solid var(--kit-accent);
    padding: 0.35rem;
  }
  .template {
    height: clamp(17rem, 42vh, 42rem);
    min-width: 0;
    display: grid;
    grid-template-rows: minmax(0, 1fr);
    grid-template-columns: minmax(0, 1fr);
  }
</style>
