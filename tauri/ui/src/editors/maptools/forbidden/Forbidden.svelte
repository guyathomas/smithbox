<script lang="ts">
  import { tick } from 'svelte'
  import { resource } from '$lib/api'
  import { Button, Checkbox, Combo, EmptyState, ErrorPanel, NumberField, Section, Select, t } from '$lib/kit'
  import type { Action, BoxInfo, Info } from '../../../bindings/ed-maptools/forbidden'
  import { useMaps, isOf, run } from '../../map/ui/shared.svelte'
  import Display from './Display.svelte'

  const { api, view } = useMaps()
  const l = (name: string, ...args: unknown[]) => t('MAP_MfrEditor_' + name, ...args)
  const types = $derived([
    { value: '1', label: t('MAP_Forbidden_Region_Save_Limit') },
    { value: '2', label: t('MAP_Forbidden_Region_Multiplay_Limit') },
  ])
  const fields = ['Center', 'Size', 'Rotate'] as const
  const source = resource(() => api.call('map/forbidden/page', view.view), {
    outdated: (e) =>
      isOf(e, api.id, view.view) ||
      (e.kind === 'doc-changed' && e.project === api.id) ||
      (e.kind === 'settings-changed' && (!e.keys.length || e.keys.some((k) => k.includes('Forbidden_Region')))),
  })
  const hover = resource(() => api.call('map/forbidden/hover', view.view))
  let query = $state('')
  let type = $state('0')
  let exact = $state(false)
  let working = $state(false)
  // The previous page stays visible during a refresh. Its revision cannot be used for another action.
  const busy = $derived(working || source.loading)
  let list = $state<HTMLSelectElement>()
  const page = $derived(source.value?.view === view.view ? source.value : undefined)
  const file = $derived(page?.document)
  const index = $derived(page?.selected)
  const entry = $derived(index == null ? undefined : file?.entries[index])
  const current = $derived(page?.maps.find(([id]) => id === page?.current)?.[1])
  const summary = $derived.by(() => {
    const all = file?.entries ?? []
    return {
      saves: all.filter((e) => e.kind === 1).length,
      multi: all.filter((e) => e.kind === 2).length,
      outside: all.filter((e) => e.outside).length,
    }
  })
  const rows = $derived(
    (file?.entries ?? [])
      .map((e, i) => ({ i, kind: e.kind, label: row(i, e) }))
      .filter(({ label, kind }) => {
        if (type !== '0' && Number(type) !== kind) return false
        const text = label.toLowerCase()
        const search = query.toLowerCase().trim()
        if (!search) return true
        return exact ? text === search : search.split(/\s+/).every((q) => text.includes(q))
      }),
  )

  function row(i: number, e: BoxInfo) {
    const name = types.find((t) => t.value === String(e.kind))?.label ?? e.kind
    return [i, name, e.center.map((n) => n.toFixed(1)).join(', ')].join(' · ')
  }
  $effect(() => {
    const id = view.view
    return () => {
      void api.call('map/forbidden/hide', id).catch(() => {})
    }
  })
  $effect(() => {
    if (!page?.editing) return
    const timer = setInterval(hover.refresh, 200)
    return () => clearInterval(timer)
  })
  $effect(() => {
    if (index == null || !list) return
    const current = list
    const value = String(index)
    void tick().then(() => {
      current.value = value
      if (current.selectedIndex >= 0) current.selectedOptions[0]?.scrollIntoView({ block: 'nearest' })
    })
  })
  type Snapshot = Pick<Info, 'revision' | 'view'>
  const snapshot = $derived(page && { view: page.view, revision: page.revision })
  async function edit(action: Action, target: Snapshot | undefined = page) {
    if (!target || working) return
    working = true
    try {
      await api.call('map/forbidden/edit', { view: target.view, revision: target.revision, action })
    } finally {
      source.refresh()
      // refresh schedules the next request in an effect.
      await tick()
      working = false
    }
  }
  async function change(
    text: string,
    target: { axis: number; kind: (typeof fields)[number]; snapshot: Snapshot; v: number[] },
  ) {
    const n = Number(text)
    if (!text.trim() || !Number.isFinite(n)) throw new Error(t('MAP_Mfr_Invalid_Point'))
    const [x, y, z] = target.v
    const point: [number, number, number] = [x!, y!, z!]
    point[target.axis] = n
    return edit({ kind: target.kind, point }, target.snapshot)
  }
</script>

<Display />
{#if source.error}
  <ErrorPanel error={source.error} onretry={source.refresh} />
{:else if page}
  {#if !page.maps.length}
    <EmptyState title={l('No_Maps')} />
  {:else}
    <Section title={l('Map_Header')} tip={l('Hint')}>
      <Combo
        disabled={busy}
        label={l('Map_Header')}
        target={snapshot}
        value={String(page.current)}
        options={page.maps.map(([id, label]) => ({ value: String(id), label }))}
        onselect={(value, target) => edit({ kind: 'Map', id: Number(value) }, target)}
      />
      {#if !file}
        <p>{l('No_File', current)}</p>
        <Button disabled={busy} onclick={() => run(edit({ kind: 'Create' }))}>{l('Create_File')}</Button>
      {:else}
        <p>{l('File_Info', file.entries.length, summary.saves, summary.multi)}</p>
        <p>{l('Grid_Info', file.depth, file.size, file.origin[0], file.origin[2])}</p>
        {#if file.modified}<p>{l('Modified')}</p>{/if}
        {#if summary.outside}<p role="status">{l('Outside_Grid', summary.outside)}</p>{/if}
      {/if}
    </Section>
    <Section title={l('Viewport_Header')}>
      <Checkbox
        checked={page.editing}
        disabled={busy || (!page.viewport && !page.editing)}
        onchange={(enabled) => edit({ kind: 'Edit', enabled })}
      >
        {l('Edit_In_Viewport')}
      </Checkbox>
      {#if page.placing}
        <p>{l('Placing')}</p>
      {:else if page.editing}
        <p>{hover.value ? l('Hovered', hover.value.index, hover.value.map) : l('Hovered_None')}</p>
        {#if entry}<p>{l('Gizmo_Hint')}</p>{/if}
      {/if}
      {#if page.missed}<p role="alert">{l('Place_Nothing_Hit')}</p>{/if}
    </Section>
    {#if file}
      <Section title={l('List_Header')}>
        <Select
          label={l('List_Header')}
          value={type}
          options={[{ value: '0', label: l('Type_All') }, ...types]}
          onselect={(v) => (type = v)}
        />
        <div class="row">
          <input
            type="search"
            class="kit-input"
            aria-label={t('MAP_Mfr_Filter')}
            placeholder={t('MAP_Mfr_Filter')}
            bind:value={query}
          />
          <Checkbox checked={exact} onchange={(v) => (exact = v)}>{t('MAP_Mfr_Exact')}</Checkbox>
        </div>
        <select
          size={7}
          disabled={busy}
          aria-label={l('List_Header')}
          bind:this={list}
          onchange={(event) => run(edit({ kind: 'Select', index: Number(event.currentTarget.value) }))}
          ondblclick={() => {
            if (page?.viewport && entry) run(edit({ kind: 'Frame' }))
          }}
        >
          {#each rows as item (item.i)}
            <option value={String(item.i)} selected={item.i === index}>{item.label}</option>
          {/each}
        </select>
      </Section>
    {/if}
    {#if entry}
      <Section title={l('Fields_Header', index)}>
        <Select
          label={t('MAP_Mfr_Type')}
          disabled={busy}
          target={snapshot}
          value={String(entry.kind)}
          options={types}
          onselect={(v, target) => edit({ kind: 'Type', multi: v === '2' }, target)}
        />
        {#each fields as kind (kind)}
          {const field = $derived(kind === 'Rotate' ? 'Rotation' : kind)}
          {const v = $derived(kind === 'Center' ? entry.center : kind === 'Size' ? entry.size : entry.rotation)}
          <div class="coordinates">
            <span>{l(field)}</span>
            {#each v as component, axis (axis)}
              <NumberField
                readonly={busy}
                value={String(Number(component.toFixed(4)))}
                label={l(field) + ' ' + 'XYZ'[axis]}
                target={{ axis, kind, v, snapshot: { view: page.view, revision: page.revision } }}
                oncommit={change}
              />
            {/each}
          </div>
        {/each}
        {#if entry.mirrored}<p>{l('Mirrored')}</p>{/if}
        <p>{l('Cell', entry.cell)}</p>
        <div class="row">
          <Button disabled={busy || !page.viewport} onclick={() => run(edit({ kind: 'Frame' }))}>{l('Frame')}</Button>
          <Button disabled={busy} onclick={() => run(edit({ kind: 'Duplicate' }))}>{l('Duplicate')}</Button>
          <Button disabled={busy} onclick={() => run(edit({ kind: 'Delete' }))}>{l('Delete')}</Button>
          <Button disabled={busy} onclick={() => run(edit({ kind: 'Reset' }))}>{l('Reset_Rotation')}</Button>
        </div>
      </Section>
    {/if}
    <Section title={l('Create_Header')}>
      <Select
        label={l('Create_Header')}
        disabled={busy}
        target={snapshot}
        options={types}
        value={page.multi ? '2' : '1'}
        onselect={(v, target) => edit({ kind: 'NewType', multi: v === '2' }, target)}
      />
      <div class="row">
        <Button disabled={busy || (!page.viewport && !page.placing)} onclick={() => run(edit({ kind: 'Place' }))}>
          {l(page.placing ? 'Place_Cancel' : 'Place')}
        </Button>
        <Button disabled={busy || !page.viewport} onclick={() => run(edit({ kind: 'InFront' }))}>
          {l('Add_In_Front')}
        </Button>
        <Button disabled={busy || !page.can_fit} onclick={() => run(edit({ kind: 'Around' }))}>
          {l('Fit_Selection')}
        </Button>
      </div>
    </Section>
    <Section title={l('Grid_Header')}>
      <Button disabled={busy || !file?.entries.length} onclick={() => run(edit({ kind: 'FitGrid' }))}>
        {l('Fit_Grid')}
      </Button>
    </Section>
  {/if}
{/if}

<style>
  p {
    margin: 0.3rem 0;
    overflow-wrap: anywhere;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
    align-items: center;
    margin: 0.4rem 0;
  }
  .coordinates {
    display: grid;
    grid-template-columns: minmax(4rem, 1fr) repeat(3, minmax(0, 1fr));
    gap: 0.3rem;
    align-items: center;
    margin-top: 0.3rem;
  }
  .row input {
    min-width: 0;
    flex: 1;
  }
  select {
    width: 100%;
    color: inherit;
    font: inherit;
    background: var(--kit-input);
    border: 1px solid var(--kit-border);
  }
  option {
    padding: 0.25rem;
  }
</style>
