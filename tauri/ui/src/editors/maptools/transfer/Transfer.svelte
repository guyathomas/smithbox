<script lang="ts">
  import { resource } from '$lib/api'
  import {
    Button,
    Checkbox,
    Combo,
    EmptyState,
    ErrorPanel,
    finishEdits,
    SearchField,
    Section,
    t,
    TextField,
  } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import Browser from '$lib/preview/Browser.svelte'
  import type { ModelChoice } from '../../../bindings/ed-preview/browser'
  import type { AssignPiece, PartPlan, PiecePlan, Scan, TextureScan } from '../../../bindings/ed-maptools/transfer'
  import { isOf, run, useMaps } from '../../map/ui/shared.svelte'
  import { confirm } from '../lists/actions'
  import Review from './Review.svelte'

  let { kind }: { kind: 'Parts' | 'Piece' | 'Textures' } = $props()
  const { api, view } = useMaps()
  const label = (key: string, ...args: unknown[]) => t('MAP_Transfer_' + key, ...args)
  const part = (key: string, ...args: unknown[]) => t('MAP_PartTransfer_' + key, ...args)
  const texture = (key: string, ...args: unknown[]) => t('MAP_TextureTransfer_' + key, ...args)
  const port = (key: string, ...args: unknown[]) => t('MAP_MapPiecePort_' + key, ...args)
  const files = resource(() => api.call('map/transfer/files'))
  const prefs = settingsOf([
    'MapEditor_PartTransfer_Move_To_Orb',
    'MapEditor_PartTransfer_Rename_Parts',
    'MapEditor_PartTransfer_Copy_Textures',
    'MapEditor_Model_Selector_Port_Textures',
  ])
  const canCopy = $derived(files.value?.textures ?? false)
  const copy = $derived(
    kind === 'Textures' ||
      (canCopy &&
        (kind === 'Piece'
          ? (prefs.values.MapEditor_Model_Selector_Port_Textures ?? true)
          : (prefs.values.MapEditor_PartTransfer_Copy_Textures ?? true))),
  )
  let sourceId = $state<number>()
  let sourceMap = $state<string>()
  let destination = $state('')
  let model = $state.raw<ModelChoice>()
  let number = $state('')
  let assign = $state(true)
  let selectionOnly = $state(false)
  let filter = $state('')
  let start = $state(0)
  const count = 45
  let checked = $state<Record<number, boolean>>({})
  const ids = $derived(
    Object.keys(checked)
      .map(Number)
      .filter((id) => checked[id]),
  )
  const outdated = (e: import('$lib/api').Event) =>
    isOf(e, api.id, view.view) || (e.kind === 'doc-changed' && e.project === api.id)
  const opened = resource(
    () => api.call('map/transfer/parts', { view: view.view, source: null, filter: '', start: 0, count: 0 }),
    { outdated },
  )
  const maps = $derived(opened.value?.maps ?? [])
  const target = $derived(destination || maps.find((m) => m.active)?.name || maps[0]?.name || '')
  const chosen = $derived(maps.find((m) => m.name === target))
  const sources = $derived(maps.filter((m) => m.name !== target))
  const source = $derived(kind === 'Parts' ? (sources.find((m) => m.id === sourceId) ?? sources[0]) : chosen)
  const page = resource(
    () =>
      api.call('map/transfer/parts', {
        view: view.view,
        source: source?.id ?? null,
        filter,
        start,
        count: kind === 'Parts' ? count : 0,
        for_texture_scan: kind === 'Textures',
      }),
    { outdated },
  )
  const data = $derived(page.value)
  const options = $derived(
    (kind === 'Piece' ? (files.value?.maps ?? []) : maps.map((m) => m.name)).map((name) => ({
      label: name,
      value: name,
    })),
  )
  let ready = $state.raw<{
    view: number
    target: string
    piece?: PiecePlan
    assign?: AssignPiece
    parts?: PartPlan
    scan?: TextureScan
  }>()
  let generation = 0
  $effect(() => {
    void view.view
    return () => {
      generation++
      ready = undefined
    }
  })
  let review = $state<ReturnType<typeof Review>>()
  let busy = $state(false)
  let status = $state('')
  let details = $state<string[]>([])
  let cancel = $state<() => Promise<unknown>>()
  let progress = $state<number | null>(null)
  let message = $state('')
  const enabled = $derived(
    !!target &&
      !busy &&
      !page.loading &&
      (kind === 'Piece'
        ? !!model?.assetMapId
        : kind === 'Parts'
          ? !!chosen && !!source && ids.length > 0
          : !!chosen && (!selectionOnly || !!data?.selected.length)),
  )
  const errors = $derived(files.error ?? opened.error ?? page.error)

  function reset() {
    generation++
    ready = undefined
    checked = {}
    start = 0
    status = ''
    details = []
  }

  function select(items: number[], value: boolean) {
    for (const id of items) checked[id] = value
  }

  function chooseMap(map: string) {
    if (busy || map === sourceMap) return
    sourceMap = map
    model = undefined
    number = ''
    reset()
  }

  function chooseModel(item: ModelChoice) {
    if (busy) return
    if (item.id !== model?.id || item.assetMapId !== model?.assetMapId) number = ''
    model = item
    ready = undefined
  }

  const events = {
    onprogress: (info: { progress: number | null; message: string }) => {
      progress = info.progress
      message = info.message
    },
  }

  async function prepare() {
    if (!enabled) return
    finishEdits()
    const current = view.view
    const turn = ++generation
    const name = target
    const at = chosen
    busy = true
    ready = undefined
    status = ''
    details = []
    message = ''
    progress = null
    try {
      let piece: PiecePlan | undefined
      let assignment: AssignPiece | undefined
      let parts: PartPlan | undefined
      let origin: Scan['origin']
      if (kind === 'Piece') {
        if (!model?.assetMapId) return
        const input = { source_map: model.assetMapId, stem: model.id, target: name, number: number.trim() || null }
        if (assign && at && data?.selected_pieces.length)
          assignment = { view: current, doc: at.id, version: at.version, objects: data.selected_pieces }
        piece = await api.call('map/transfer/plan', input)
        origin = { Piece: { asset_map: input.source_map, stem: input.stem } }
      } else if (kind === 'Parts') {
        if (!source || !at) return
        const objects = ids
        const request = {
          view: current,
          source: source.id,
          source_version: source.version,
          target: at.id,
          target_version: at.version,
          objects,
        }
        parts = await api.call('map/transfer/preview', request)
        origin = { Map: { doc: request.source, objects } }
      } else {
        if (!at) return
        origin = { Map: { doc: at.id, objects: selectionOnly ? (data?.selected ?? []) : null } }
      }
      let scan: TextureScan | undefined
      if (copy) {
        const task = api.startTask('map/transfer/scan', { view: current, target: name, origin }, events)
        cancel = () => task.cancel()
        scan = await task.done
      }
      if (generation === turn && view.view === current && target === name)
        ready = { view: current, target: name, piece, assign: assignment, parts, scan }
    } finally {
      busy = false
      cancel = undefined
    }
  }

  async function apply() {
    if (!ready || busy) return
    const plan = ready
    if (plan.view !== view.view || plan.target !== target) {
      ready = undefined
      throw new Error(texture('Stale'))
    }
    const chosen = review?.choices()
    const images = chosen?.targets.length && chosen.requests.length ? chosen : null
    if (!plan.parts && !plan.piece && !images) throw new Error(label('NoTextures'))
    const count = plan.parts?.transferable ?? 0
    const lines = [label('Writes', plan.target)]
    if (plan.piece) lines.push(plan.piece.target_path)
    if (plan.parts) lines.push(label('Copies', count, plan.parts.models.length))
    if (images) lines.push(label('SaveImages', images.requests.length, images.targets.length))
    busy = true
    try {
      const confirmed =
        images && plan.scan
          ? await api.call('map/transfer/dirty', { view: plan.view, id: plan.scan.id, targets: images.targets })
          : []
      if (view.view !== plan.view || ready !== plan) return
      if (confirmed.length) lines.push(label('Dirty'), ...confirmed.map((entry) => entry.path))
      if (!(await confirm(label('Apply'), lines.join('\n')))) return
      if (view.view !== plan.view || ready !== plan) return
      progress = null
      message = ''
      ready = undefined
      if (plan.piece) {
        const task = api.startTask('map/transfer/piece', { plan: plan.piece, assign: plan.assign ?? null }, events)
        cancel = () => task.cancel()
        const result = await task.done
        status = port('Done', result.request.stem, result.target_stem, result.target_path)
        number = ''
        files.refresh()
      } else if (plan.parts) {
        const task = api.startTask('map/transfer/duplicate', plan.parts, events)
        cancel = () => task.cancel()
        const done = await task.done
        status = part('Done', done.parts.length, plan.target, done.files.length)
        details = [...done.files, ...Object.entries(done.failed).map(([key, value]) => key + ' · ' + value)]
        checked = {}
        files.refresh()
      }
      if (plan.scan && images) {
        const task = api.startTask(
          'map/transfer/copy',
          { view: plan.view, id: plan.scan.id, ...images, confirmed },
          events,
        )
        cancel = () => task.cancel()
        const done = await task.done
        status = [status, label('Images', done.added, done.low_detail, done.report.saved.length)]
          .filter(Boolean)
          .join('\n')
        details = [
          ...details,
          ...done.errors,
          ...done.report.warnings,
          ...done.report.failed.map((f) => f.error.message),
        ]
        if (done.skipped.length) details.push(label('Skipped', done.skipped.join(', ')))
        if (status && done.report.failed.length) details.push(label('Unsaved'))
      }
    } catch (error) {
      if (status && (plan.piece || plan.parts)) {
        status += '\n' + label('Partial')
        details.push(error instanceof Error ? error.message : String(error))
      } else throw error
    } finally {
      busy = false
      cancel = undefined
    }
  }
</script>

<div class="transfer">
  {#if errors}
    <ErrorPanel
      error={errors}
      onretry={() => {
        page.refresh()
        opened.refresh()
        files.refresh()
      }}
    />
  {:else if ready}
    <Section title={label('Review')}>
      <strong>{ready.target}</strong>
      {#if ready.piece}
        <code>{ready.piece.source_path}</code>
        <code>→ {ready.piece.target_path}</code>
        {#if ready.assign}<p>{label('Assign', ready.assign.objects.length)}</p>{/if}
      {:else if ready.parts}
        <p>{label('Copies', ready.parts.transferable, ready.parts.models.length)}</p>
        {#each ready.parts.models as [model, piece] (model)}
          <code>{model} → {piece.target_stem}</code>
        {/each}
        {#each Object.entries(ready.parts.failed) as [name, why] (name)}
          <p>{name} · {why}</p>
        {/each}
      {/if}
      <div class="bar">
        <Button
          primary
          disabled={busy ||
            ready.parts?.transferable === 0 ||
            (!ready.parts && !ready.piece && (!ready.scan?.missing.length || !ready.scan?.target_binders.length))}
          onclick={() => run(apply())}
        >
          {label('Apply')}
        </Button>
        <Button disabled={busy} onclick={() => (ready = undefined)}>{label('Back')}</Button>
      </div>
    </Section>
    {#if ready.scan}
      {#key ready.scan.id}<Review bind:this={review} data={ready.scan} disabled={busy} />{/key}
    {/if}
  {:else}
    {#if status}<p role="status">{status}</p>{/if}
    {#each details as line, i (i)}<small>{line}</small>{/each}
    {#if kind !== 'Piece' && !maps.length && !opened.loading}
      <EmptyState title={texture('No_Map')} />
    {:else}
      <Section title={part('Target_Header')}>
        <Combo
          label={label('Target')}
          value={target}
          {options}
          disabled={busy}
          onselect={(v) => {
            destination = v
            reset()
          }}
        />
        {#if kind === 'Parts'}
          {#if sources.length}
            <Combo
              label={part('Source_Header')}
              options={sources.map((m) => ({ value: String(m.id), label: m.name }))}
              value={String(source?.id ?? '')}
              disabled={busy}
              onselect={(v) => {
                sourceId = Number(v)
                reset()
              }}
            />
          {:else}<p>{part('No_Source')}</p>{/if}
          <Checkbox
            checked={prefs.values.MapEditor_PartTransfer_Move_To_Orb ?? false}
            disabled={busy}
            onchange={(v) => prefs.set({ MapEditor_PartTransfer_Move_To_Orb: v })}
          >
            {part('Move_To_Orb')}
          </Checkbox>
          <Checkbox
            checked={prefs.values.MapEditor_PartTransfer_Rename_Parts ?? true}
            disabled={busy}
            onchange={(v) => prefs.set({ MapEditor_PartTransfer_Rename_Parts: v })}
          >
            {part('Rename_Parts')}
          </Checkbox>
        {:else if kind === 'Piece'}
          {#if data?.selected_pieces.length}
            <Checkbox checked={assign} disabled={busy} onchange={(v) => (assign = v)}>
              {label('Assign', data.selected_pieces.length)}
            </Checkbox>
          {/if}
          <TextField
            label={port('ID_Header')}
            value={number}
            placeholder={label('Free')}
            disabled={busy}
            oncommit={(v) => (number = v)}
          />
        {:else}
          <Checkbox checked={selectionOnly} disabled={busy} onchange={(v) => (selectionOnly = v)}>
            {texture('Selection_Only')}
          </Checkbox>
        {/if}
        {#if canCopy && kind !== 'Textures'}
          <Checkbox
            checked={copy}
            disabled={busy}
            onchange={(v) =>
              kind === 'Piece'
                ? prefs.set({ MapEditor_Model_Selector_Port_Textures: v })
                : prefs.set({ MapEditor_PartTransfer_Copy_Textures: v })}
          >
            {port('Copy_Textures')}
          </Checkbox>
        {/if}
        <Button primary disabled={!enabled} onclick={() => run(prepare())}>
          {kind === 'Piece'
            ? label('Preview', model?.id ?? '')
            : kind === 'Parts'
              ? part('Transfer', ids.length)
              : texture('Scan')}
        </Button>
      </Section>
      {#if kind === 'Piece'}
        <div class="models" inert={busy}>
          <Browser
            kind="MapPiece"
            map={sourceMap}
            onmapchange={chooseMap}
            selected={model?.id}
            onchange={chooseModel}
            onactivate={(item) => {
              chooseModel(item)
              run(prepare())
            }}
          />
        </div>
      {:else if kind === 'Parts' && source && data}
        <Section title={part('Parts_Header')}>
          <SearchField
            value={filter}
            onfilter={(v) => {
              filter = v
              start = 0
            }}
            label={label('Filter')}
          />
          <div class="bar">
            <Button disabled={busy} onclick={() => select(data.selected, true)}>{part('Check_Selected')}</Button>
            <Button disabled={busy} onclick={() => select(data.matching, true)}>{part('Check_Shown')}</Button>
            <Button disabled={busy} onclick={() => select(data.matching, false)}>{part('Uncheck_Shown')}</Button>
            <Button disabled={busy} onclick={() => (checked = {})}>{part('Check_None')}</Button>
          </div>
          {#each data.rows as row (row.id)}
            <div class="part">
              <Checkbox checked={checked[row.id] ?? false} disabled={busy} onchange={(v) => (checked[row.id] = v)}>
                {row.name}
              </Checkbox>
              <small>{row.model} · {part(row.piece ? 'Kind_Map_Piece' : 'Kind_Object')}</small>
            </div>
          {/each}
          {#if data.matching.length > count || start}
            <div class="bar">
              <Button disabled={!start} onclick={() => (start = Math.max(0, start - count))}>←</Button>
              <span>{start + 1}–{start + data.rows.length} / {data.matching.length}</span>
              <Button disabled={start + count >= data.matching.length} onclick={() => (start += count)}>→</Button>
            </div>
          {/if}
        </Section>
      {/if}
    {/if}
  {/if}
  {#if busy}
    <div class="bar">
      <progress max="1" value={progress ?? undefined}></progress>
      {#if cancel}<Button onclick={() => cancel && run(cancel())}>{texture('Cancel')}</Button>{/if}
    </div>
    <small>{message}</small>
  {/if}
</div>

<style>
  .transfer {
    height: 100%;
    min-height: 0;
    overflow: auto;
    overflow-wrap: anywhere;
  }
  .models {
    height: clamp(18rem, 60%, 60rem);
    min-width: 0;
  }
  .bar,
  .part {
    display: flex;
    gap: 4px;
    flex-wrap: wrap;
    align-items: center;
  }
  .part {
    border-top: 1px solid var(--kit-line);
    padding: 4px 0;
    justify-content: space-between;
  }
  small,
  code {
    color: var(--kit-muted);
    display: block;
  }
  p {
    white-space: pre-line;
  }
  progress {
    min-width: 0;
    flex: 1;
  }
</style>
