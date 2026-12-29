<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, Combo, ErrorPanel, NumberField, SearchField, Section, TextField, t } from '$lib/kit'
  import type { Change, ListKind, ListPage, Revision } from '../../../bindings/ed-maptools/lists'
  import { isOf, run, useMaps } from '../../map/ui/shared.svelte'
  import { confirm, integer, l, select } from './actions'
  import Rows from './Rows.svelte'

  let {
    doc,
    kind,
    raw = $bindable(false),
    update,
  }: { doc: number; kind: ListKind; raw: boolean; update: (p: ListPage) => void } = $props()
  const { api, view } = useMaps()
  let sub = $state('')
  let filter = $state('')
  let hideBlank = $state(false)
  let start = $state(0)
  const count = 40
  const result = resource(
    () =>
      api.call('map/lists/show', { doc, map: sub || null, filter, start, count, hide_blank: hideBlank, raw: false }),
    {
      outdated: (e) =>
        isOf(e, api.id) || ((e.kind === 'files-changed' || e.kind === 'doc-changed') && e.project === api.id),
    },
  )
  const data = $derived(result.value)
  const owner = $derived(data?.owner)
  const groups = $derived(data?.maps ?? [])
  const group = $derived(groups.find((m) => m.map === sub) ?? (kind === 'Tokens' ? groups[0] : undefined))
  const map = $derived(group?.map ?? null)
  const options = $derived([
    ...(kind === 'Threads' ? [{ label: l('All'), value: '' }] : []),
    ...groups.map((m) => ({ value: m.map, label: m.map + ' ' + m.alias + ' (' + m.count + ')' })),
  ])
  const target = $derived({ doc: data?.doc ?? doc, version: data?.version ?? 0 })
  let draft = $state('')
  let captured = $state.raw<Revision | null>(null)
  let path = $state('')
  let newMap = $state('')
  let number = $state('0')
  const blocks = resource(async () => (kind === 'Threads' ? api.startTask('map/lists/blocks').done : null), {
    outdated: (e) => e.kind === 'files-changed' && e.project === api.id,
  })
  const hex = (block: number) => '0x' + block.toString(16).toUpperCase().padStart(2, '0')
  const missing = $derived(
    groups.filter((m) => m.loaded === null && (kind === 'Threads' || m.map === map)).map((m) => m.map),
  )
  const knownBlock = $derived(blocks.value?.[newMap.trim()])
  let notice = $state('')
  let running = $state(false)

  $effect(() => {
    if (!data) return
    update(data)
    if (start >= data.total && start > 0) start = Math.max(0, start - count)
    if (sub && data.requested_map === sub && !data.maps.some((m) => m.map === sub)) sub = ''
  })
  export function refresh() {
    result.refresh()
  }

  async function change(at: Revision, change: Change) {
    await api.call('map/lists/edit', { view: view.view, target: at, change })
    refresh()
  }
  function load(map: string) {
    run(api.call('map/load-all', { view: view.view, maps: [map], preferred: null }))
  }
  async function rawText() {
    const p = await api.call('map/lists/show', {
      doc,
      map: null,
      filter: '',
      start: 0,
      count: 0,
      hide_blank: false,
      raw: true,
    })
    draft = p.text ?? ''
    captured = { doc, version: p.version }
    raw = true
  }
  async function apply() {
    if (!captured) return
    await change(captured, { Raw: { value: draft } })
    raw = false
  }
  async function add(blank: boolean) {
    const text = path.trim()
    const before = target
    if (!text || running) return
    if (blank && !(await confirm(l('Blank'), l('BlankDetail', text)))) return
    notice = ''
    running = true
    try {
      const from = await api.startTask('map/lists/import', { view: view.view, target: before, path: text, blank }).done
      notice = from ? l('Copied', from) : l('BlankAdded')
      path = ''
      refresh()
    } finally {
      running = false
    }
  }
  async function addMap() {
    const name = newMap.trim()
    await change(target, { AddMap: { map: name, block: knownBlock ?? integer(number, 0, 255) } })
    newMap = ''
    sub = name
    start = 0
  }
  async function removeMap(name: string) {
    const before = target
    if (await confirm(l('RemoveMap'), l('RemoveDetail', name))) {
      await change(before, { RemoveMap: { map: name } })
      sub = ''
      start = 0
    }
  }
  async function generate() {
    const before = target
    const name = kind === 'Threads' ? null : map
    if (await confirm(l('Generate'), l('ConfirmGenerate'))) {
      await change(before, { Generate: { map: name } })
      start = 0
    }
  }
</script>

{#if result.error}
  <ErrorPanel error={result.error} onretry={refresh} />
{:else if data}
  {#if owner}
    <Section title={l('Owner')}>
      <strong>{owner.map} {owner.alias}</strong>
      {#if owner.invasion !== null}<p>{l(owner.assumed ? 'Assumed' : 'Invasion', owner.invasion)}</p>{/if}
      {#if !owner.loaded}
        <Button onclick={() => load(owner.map)}>{l('LoadMap')}</Button>
      {:else if owner.object}
        <Button onclick={() => owner?.object && run(select(api, owner.object))}>{owner.object.name}</Button>
      {:else}
        <p>{l(owner.default ? 'Default' : 'NoOwner')}</p>
      {/if}
    </Section>
  {/if}
  {#if kind === 'Tokens' || kind === 'Threads'}
    <Section title={l('Maps')}>
      {#if options.length}
        <Combo
          label={l('Map')}
          {options}
          value={map ?? ''}
          onselect={(v) => {
            sub = v
            start = 0
          }}
        />
      {/if}
      {#each group ? [group] : groups as m (m.map)}
        <div class="bar">
          <small>{m.map}</small>
          {#if m.block !== null}<small>{l('BlockValue', m.block)}</small><code>{hex(m.block)}</code>{/if}
          {#if m.loaded === null}<Button onclick={() => load(m.map)}>{l('LoadMap')}</Button>
          {:else}<span class={{ warning: !m.matches }}>{l(m.matches ? 'Matches' : 'Different', m.loaded)}</span>
            {#if m.missing || m.past}<small>{t('MAPLST_Enemies', m.loaded, m.missing, m.past)}</small>{/if}{/if}
          <Button onclick={() => run(removeMap(m.map))}>{l('RemoveMap')}</Button>
        </div>
      {/each}
      <div class="bar">
        <TextField label={l('Map')} placeholder="m01_01_10_00" value={newMap} oncommit={(v) => (newMap = v)} />
        {#if kind === 'Threads'}
          {#if knownBlock !== undefined}
            <span>{t('MAPLST_Known_Block', knownBlock)}</span><code>{hex(knownBlock)}</code>
          {:else}
            <label>
              {l('Block')}
              <NumberField label={l('Block')} value={number} oncommit={(v) => (number = v)} />
            </label>
          {/if}
        {/if}
        <Button disabled={blocks.loading} onclick={() => run(addMap())}>{l('AddMap')}</Button>
      </div>
      <p>{l(kind + 'Hint')}</p>
      {#if missing.length}<p>{t('MAPLST_Load_To_Generate', missing.join(', '))}</p>{/if}
      <div class="bar">
        <Button primary disabled={!groups.length || !!missing.length} onclick={() => run(generate())}>
          {l('Generate')}
        </Button>
        {#if kind === 'Threads'}
          <Button onclick={() => run(change(target, 'Assign'))}>{l('Redistribute')}</Button>
        {:else if map}
          <Button onclick={() => map && run(change(target, { AddToken: { map, id: 0, at: null } }))}>
            {l('AddToken')}
          </Button>
        {/if}
      </div>
    </Section>
  {/if}

  <Section title={l('Entries', data.total)}>
    {#if raw}
      <textarea bind:value={draft} aria-label={l('Raw')} spellcheck="false" rows="16"></textarea>
      <div class="bar">
        <Button primary onclick={() => run(apply())}>{l('Apply')}</Button>
        <Button onclick={() => (raw = false)}>{l('Cancel')}</Button>
      </div>
    {:else}
      {#if kind === 'Entry'}
        <TextField
          label={l('Path')}
          value={path}
          placeholder="map:/…"
          oncommit={(v) => (path = v)}
          disabled={running}
        />
        <div class="bar">
          <Button primary disabled={running} onclick={() => run(add(false))}>{l('Add')}</Button>
          <Button disabled={running} onclick={() => run(add(true))}>{l('Blank')}</Button>
        </div>
        {#if notice}<p role="status">{notice}</p>{/if}
      {:else if kind === 'Load'}
        <div class="bar">
          <Button onclick={() => run(change(target, { AddLine: { at: null, value: data?.default_path ?? '' } }))}>
            {l('Add')}
          </Button>
          <Button onclick={() => run(change(target, { AddLine: { at: null, value: '#' } }))}>{l('Comment')}</Button>
          <Button onclick={() => run(change(target, { AddLine: { at: null, value: '' } }))}>
            {t('MAPLST_Add_Blank_Line')}
          </Button>
          <Button onclick={() => run(rawText())}>{l('Raw')}</Button>
          <Checkbox
            checked={hideBlank}
            onchange={(v) => {
              hideBlank = v
              start = 0
            }}
          >
            {t('MAPLST_Hide_Blank')}
          </Checkbox>
        </div>
      {/if}
      <SearchField
        label={l('Filter')}
        value={filter}
        onfilter={(v) => {
          filter = v
          start = 0
        }}
      />
      {#if data.total > count}
        <div class="bar">
          <Button disabled={!start} onclick={() => (start -= count)}>{l('Previous')}</Button>
          <small>{start + 1}–{Math.min(start + count, data.total)} / {data.total}</small>
          <Button disabled={start + count >= data.total} onclick={() => (start += count)}>{l('Next')}</Button>
        </div>
      {/if}
      {#if data.doc === doc && data.requested_map === (sub || null) && (!result.loading || data.rows.length)}
        <Rows {data} {map} {change} {target} filtered={!!filter || hideBlank} />
      {/if}
    {/if}
  </Section>
{/if}

<style>
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    margin-block: 6px;
  }
  p,
  small {
    color: var(--kit-muted);
    overflow-wrap: anywhere;
  }
  p {
    margin: 5px 0;
  }
  label {
    display: flex;
    align-items: center;
    gap: 4px;
    max-width: 10rem;
  }
  textarea {
    font-family: monospace;
    background: var(--kit-faint);
    color: inherit;
    resize: vertical;
    box-sizing: border-box;
    width: 100%;
    white-space: pre;
    overflow: auto;
    border: 1px solid var(--kit-line);
    padding: 6px;
  }
  .warning {
    color: var(--ImGui_AliasName_Text);
  }
</style>
