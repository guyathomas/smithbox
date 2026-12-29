<!-- The events of the animation over time (`TimeActGraphWindow.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import {
    Button,
    Checkbox,
    EmptyState,
    ErrorPanel,
    IconButton,
    Menu,
    RangeField,
    SearchField,
    t,
    Toolbar,
  } from '$lib/kit'
  import { afterSelecting, tooltip, type Anchor, type MenuItem } from '$lib/kit'
  import { defineShortcuts, navigate, settingsOf } from '$lib/shell'
  import { clampGroup, Timeline, type Band, type Before, type Drag, type Hit } from '$lib/timeline'
  import type { TimeActGraph } from '../../../bindings/ed-tae/ui'
  import AddEvent from './AddEvent.svelte'
  import { eventMenu, graphCog, importedMenu, isFiltering, trackMenu, type GraphActions } from './graph-menus'
  import { settingKeys } from './menus'
  import { usePlayer } from './player.svelte'
  import { useTransport } from '../viewport/transport.svelte'
  import { panelOutdated, run, useTimeActs } from './shared.svelte'

  const { api, view } = useTimeActs()
  const settings = settingsOf(settingKeys)
  const outdated = panelOutdated(api.id, () => view.view)
  const answer = resource(() => api.call('tae/graph', { view: view.view }), {
    outdated: (event, value) => event.kind === 'settings-changed' || outdated(event, value),
  })
  const graph = $derived(answer.value)
  const animation = $derived(graph?.animation ?? null)
  const canEdit = $derived(!!graph && animation !== null && !graph.import)
  const target = $derived({ animation })
  const length = $derived(graph?.length ?? 0)

  let timeline = $state<ReturnType<typeof Timeline>>()
  let addButton = $state<HTMLButtonElement>()
  let adding = $state.raw<{ anchor: HTMLElement | Anchor; frame: number }>()

  const transport = useTransport()
  const player = usePlayer(
    () => length,
    () => {
      const active = transport.active
      return active?.status?.animation === animation ? active : undefined
    },
  )
  $effect(() => {
    void animation
    player.reset()
    adding = undefined
  })

  const types = resource(async () =>
    adding && animation !== null ? await api.call('tae/graph/event-types', { view: view.view }) : undefined,
  )

  // Editing

  const ofView = () => ({ view: view.view })
  /** With what is selected once a click before this one has arrived. */
  const later = (work: () => Promise<unknown>) => () => run(afterSelecting(work))
  const pasteAt = (frame: number) => api.call('tae/graph/paste', { ...ofView(), frame })
  const act: GraphActions = {
    copy: later(() => api.call('tae/graph/copy', ofView())),
    paste: (frame) => run(pasteAt(frame)),
    duplicate: later(() => api.call('tae/graph/duplicate', ofView())),
    remove: later(() => api.call('tae/event/delete', { ...ofView(), events: null })),
    revert: later(() => api.call('tae/event/revert', { ...ofView(), events: null })),
    selectAll: () => run(api.call('tae/graph/select-all', ofView())),
    change: (change) => run(api.call('tae/graph/tracks', { ...ofView(), change })),
    goToSource: () => {
      const origin = graph?.import?.origin
      if (origin != null) run(api.call('tae/view/select-animation', { ...ofView(), animation: origin }))
    },
    fit: () => timeline?.fit(),
    fitSelection,
  }

  const context = 'tae/graph'
  const here = () => Math.round(player.at)
  defineShortcuts([
    { id: 'Copy', context, run: act.copy },
    { id: 'Paste', context, run: () => act.paste(here()) },
    { id: 'Duplicate', context, run: act.duplicate },
    { id: 'Delete', context, run: act.remove },
    { id: 'SelectAll', context, run: act.selectAll },
  ])

  function fitSelection() {
    const chosen = (graph?.bars ?? []).filter(({ selected }) => selected)
    if (!chosen.length) return
    const ends = chosen.map(({ end }) => end ?? extent.end)
    timeline?.fit({ start: Math.min(...chosen.map(({ start }) => start)), end: Math.max(...ends) }, 1)
  }

  // The timeline

  const extent = $derived({ start: graph?.extent[0] ?? 0, end: graph?.extent[1] ?? 0 })
  const bands = $derived<Band[]>([
    ...(graph?.import
      ? [{ from: -Infinity, to: Infinity, color: 'var(--timeline-locked)', over: true, ruler: false }]
      : []),
    { from: -Infinity, to: 0, color: 'var(--timeline-outside)', over: true },
    { from: length, to: Infinity, color: 'var(--timeline-outside)', over: true },
    { from: 0, to: 0, edge: 'var(--kit-text)', over: true },
    { from: length, to: length, edge: 'var(--kit-text)', over: true },
  ])

  /** What is moved stops as one where the graph begins, as in Rust. */
  const limit = (drag: Drag, { selected, extent: { start } }: Before): Drag =>
    drag.kind === 'move'
      ? { ...drag, by: clampGroup(drag.by, selected, { start: Math.min(start, selected.start), end: Infinity }) }
      : drag

  const frames = (at: number) => String(Math.round(at * 100) / 100)
  function readout(id: unknown, by: { start: number; end: number }) {
    const bar = graph?.bars.find((bar) => bar.id === id)
    if (!bar) return undefined
    return `${frames(bar.start + by.start)} – ${bar.end === null ? '' : frames(bar.end + by.end)}`
  }

  function menu(hit: Hit, graph: TimeActGraph): MenuItem[] {
    if (hit.on === 'label') return trackMenu(graph.tracks[hit.row]!, graph, act)
    if (hit.on === 'ruler') return []
    if (graph.import) return importedMenu(graph, act)
    return hit.on === 'bar' ? eventMenu(graph, act) : []
  }

  /** Beside the events a right click drops the selection, and offers what can be added there. */
  function oncontext(hit: Hit, { x, y }: { x: number; y: number }) {
    if (!canEdit || (hit.on !== 'track' && hit.on !== 'below')) return false
    run(api.call('tae/graph/pick', { ...ofView(), pick: { kind: 'none' } }))
    const anchor = { left: x, right: x, top: y, bottom: y }
    adding = { anchor, frame: Math.max(Math.round(hit.at), 0) }
    return true
  }

  const step = (by: number) => (event: MouseEvent) => player.step(event.shiftKey ? by * 10 : by)
</script>

{#if answer.error && !graph}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if graph}
  <div class="panel">
    <Toolbar label={t('TAE_GraphWindow_Playback_Menu')}>
      <Button icon={player.playing ? 'Pause' : 'Play'} disabled={animation === null} onclick={player.toggle}>
        {t(player.playing ? 'TAE_GraphWindow_Pause' : 'TAE_GraphWindow_Play')}
      </Button>
      <Button icon="Stop" disabled={animation === null} onclick={player.start}>{t('TAE_GraphWindow_Stop')}</Button>
      <IconButton icon="StepBackward" label={t('TAE_GraphWindow_To_Start_TT')} onclick={player.start} />
      <IconButton icon="Backward" label={t('TAE_GraphWindow_Previous_Frame_TT')} onclick={step(-1)} />
      <IconButton icon="Forward" label={t('TAE_GraphWindow_Next_Frame_TT')} onclick={step(1)} />
      <IconButton icon="StepForward" label={t('TAE_GraphWindow_To_End_TT')} onclick={player.end} />
      <Checkbox checked={player.loop} onchange={(on) => void (player.loop = on)} tip={t('TAE_GraphWindow_Loop_TT')}>
        {t('TAE_GraphWindow_Loop')}
      </Checkbox>
      <div class="speed" {@attach tooltip(t('TAE_GraphWindow_Speed_Label'))}>
        <RangeField
          value={player.speed}
          range={{ min: 0.05, max: 2, step: 0.05, perUnit: 100 }}
          label={t('TAE_GraphWindow_Speed_Label')}
          onchange={(speed) => void (player.speed = speed)}
          live
          bare
        />
      </div>
      <IconButton icon="Minus" label={t('TAE_GraphWindow_Zoom_Out')} onclick={() => timeline?.zoom(1 / 1.25)} />
      <IconButton
        icon="Plus"
        label={t('TAE_GraphWindow_Zoom_In')}
        tip={t('TAE_GraphWindow_Zoom_TT')}
        onclick={() => timeline?.zoom(1.25)}
      />
      <IconButton icon="Expand" label={t('TAE_GraphWindow_Zoom_Fit_TT')} onclick={act.fit} />
      <IconButton
        icon="Crosshairs"
        label={t('TAE_GraphWindow_Zoom_Selection_TT')}
        disabled={!graph.selected.length}
        onclick={fitSelection}
      />
      <Button
        bind:element={addButton}
        icon="Plus"
        disabled={!canEdit}
        onclick={() => (adding = adding ? undefined : { anchor: addButton!, frame: here() })}
      >
        {t('TAE_GraphWindow_Add_Event')}
      </Button>
      <span class="text">{t('TAE_GraphWindow_Frame', here())}</span>
      {#if graph.import}
        <span class="text muted" {@attach tooltip({ text: t('TAE_GraphWindow_Imported_Read_Only_TT'), wide: true })}>
          {t(
            graph.import.origin === null ? 'TAE_GraphWindow_Imported_Missing' : 'TAE_GraphWindow_Imported_Read_Only',
            graph.import.name,
          )}
        </span>
      {/if}
      {#if isFiltering(graph)}
        <Button tip={t('TAE_GraphWindow_Show_All_Types_TT')} onclick={() => act.change({ kind: 'ShowAll' })}>
          {graph.only === null
            ? t('TAE_GraphWindow_Show_All_Types_Hidden', graph.hiddenTypes)
            : t('TAE_GraphWindow_Show_All_Types_Solo', graph.only)}
        </Button>
      {/if}
    </Toolbar>
    <div class="top">
      <Menu icon="Cogs" label={t('EDITOR_CogMenu_TT')} items={() => graphCog(graph, settings, player, act)} />
      <div class="search">
        <SearchField
          value={graph.eventFilter}
          onfilter={(text) => api.call('tae/view/filter-events', { ...ofView(), text })}
          onleave={() => timeline?.focus()}
          label={t('TAE_GraphWindow_Event_Filter')}
          placeholder={t('TAE_GraphWindow_Event_Filter')}
          tip={t('TAE_GraphWindow_Event_Filter_TT')}
        />
      </div>
    </div>
    {#if animation === null}
      <EmptyState title={t('TAE_PropertiesWindow_No_Animation_Selected')} />
    {:else}
      <div class="timeline">
        <Timeline
          bind:this={timeline}
          {target}
          label={t('TAE_FiltersTool_Graph_Header')}
          rows={graph.rows}
          bars={graph.bars}
          {bands}
          {extent}
          seekable={{ start: 0, end: length }}
          playhead={player.at}
          playing={player.playing}
          viewKey={String(animation)}
          frameWidth={(settings.values.TimeActEditor_Graph_Frame_Width ?? 10) / 14}
          gutter={(settings.values.TimeActEditor_Graph_Display_Event_Names ?? true) ? 14 : 0}
          gesture={({ alt }) => ({ exact: alt })}
          {limit}
          onpick={(pick) => api.call('tae/graph/pick', { ...ofView(), pick })}
          oncommit={(drag, { animation }) =>
            animation === null ? undefined : api.call('tae/graph/drag', { ...ofView(), animation, drag })}
          onseek={(at) => player.seek(at)}
          actions={{ play: player.toggle, step: player.step, start: player.start, end: player.end }}
          nudge={() => (canEdit ? graph.selected[0] : undefined)}
          {oncontext}
          menu={(hit) => menu(hit, graph)}
          tip={(hit) => (hit.on === 'bar' ? hit.bar.label : undefined)}
          readout={(drag) => {
            if (drag.kind === 'move') return readout(drag.id, { start: drag.by, end: drag.by })
            if (drag.kind === 'start') return readout(drag.id, { start: drag.by, end: 0 })
            return drag.kind === 'end' ? readout(drag.id, { start: 0, end: drag.by }) : undefined
          }}
        />
      </div>
    {/if}
  </div>
  {#if adding}
    <AddEvent
      anchor={adding.anchor}
      frame={adding.frame}
      types={types.value}
      hasEvents={graph.bars.length > 0}
      copied={graph.copied}
      {act}
      oncreate={(eventType, frame) => run(api.call('tae/graph/create', { ...ofView(), eventType, frame }))}
      onclose={() => (adding = undefined)}
    />
  {/if}
{/if}

<style>
  .panel {
    --timeline-locked: rgb(45% 45% 60% / 0.25);
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .panel :global(.toolbar) {
    flex-wrap: wrap;
  }

  .top {
    display: flex;
    align-items: flex-start;
    gap: 0.3rem;
    padding: 0.3rem;
  }

  .search {
    flex: 1;
    min-width: 0;
  }

  .speed :global(.number) {
    width: 5rem;
  }

  .text {
    white-space: nowrap;
    align-self: center;
    margin-left: 0.4rem;
  }

  .muted {
    color: var(--kit-muted);
  }

  .timeline {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }
</style>
