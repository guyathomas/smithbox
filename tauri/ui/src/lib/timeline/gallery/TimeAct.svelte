<!-- The Time Act Editor's graph: a row for each type of event, with more lanes where they overlap. The change is seen while an
     event is dragged, so its rows and the limits need those from before the drag. -->
<script lang="ts">
  import { IconButton, latest, t, Toolbar, type MenuItem } from '$lib/kit'
  import {
    clampGroup,
    packLanes,
    Timeline,
    type Band,
    type Bar,
    type Before,
    type Drag,
    type Hit,
    type Row,
    type Span,
  } from '..'
  import { documentOf, playerOf, selectionOf } from './rust.svelte'

  interface Event {
    id: number
    type: number
    start: number
    end: number | null
  }

  const { log }: { log: (text: string) => void } = $props()

  const NAMES: Record<number, string> = {
    0: 'JumpTable',
    1: 'AttackBehavior',
    16: 'Blend',
    96: 'SpawnOneShotFFX',
    128: 'PlaySound_CenterBody',
    224: 'SetTurnSpeed',
    300: 'JumpTable_Scaled',
    795: 'AddStateInfo',
  }
  const LENGTH = 74.4
  const PADDING = 10

  // Rust

  const event = (id: number, type: number, start: number, end: number | null): Event => ({ id, type, start, end })
  const graph = documentOf<readonly Event[]>([
    event(1, 0, -4, 12),
    event(2, 0, 20, 34),
    event(3, 0, 30, 48),
    event(4, 1, 24, 31),
    event(5, 1, 52.4, 58.4),
    event(6, 16, 0, 8),
    event(7, 96, 26, 27),
    event(8, 96, 26, 27),
    event(9, 96, 54, 55),
    event(10, 128, 12, 13),
    event(11, 128, 25, 26),
    event(12, 128, 51, 52),
    event(13, 224, 10, null),
    event(14, 300, 40, 64),
    event(15, 795, 0, 90),
  ])
  const selection = selectionOf()
  let collapsed = $state.raw<readonly number[]>([])

  /** The end of an event that has none is the end of the timeline. */
  function extentOf(events: readonly Event[]): Span {
    const starts = events.map(({ start }) => start)
    const ends = events.map(({ start, end }) => end ?? start)
    return { start: Math.floor(Math.min(0, ...starts)) - PADDING, end: Math.ceil(Math.max(LENGTH, ...ends)) + PADDING }
  }
  const extent = $derived(extentOf(graph.now))
  const seekable = { start: 0, end: LENGTH }
  const player = playerOf(() => seekable)

  function colorOf(type: number): string {
    const hue = Math.fround(Math.fround(type * Math.fround(0.618034)) % 1) * 360
    return `color-mix(in srgb, black 45%, color-mix(in srgb, white 55%, hsl(${hue} 100% 50%)))`
  }

  const lanes = $derived.by(() => {
    const rows: (Row & { type: number })[] = []
    const bars: Bar[] = []
    const types = [...new Set(graph.now.map(({ type }) => type))].sort((a, b) => a - b)
    for (const type of types) {
      const first = rows.length
      const name = `[${type}] ${NAMES[type]}`
      const small = collapsed.includes(type)
      const events = graph.now.filter((event) => event.type === type).sort((a, b) => a.start - b.start)
      const places = small ? events.map(() => 0) : packLanes(events, 0.03, 1)
      for (let lane = 0; lane <= Math.max(...places); lane++) {
        const label = small ? t('TAE_GraphWindow_Track_Collapsed_Label', name) : name
        rows.push({ id: `${type}/${lane}`, type, label: lane ? '' : label })
      }
      for (const [at, { id, start, end }] of events.entries()) {
        const row = first + places[at]!
        const more = {
          hatched: id === 14,
          dull: id === 6,
          corner: id === 4 ? 'var(--ImGui_Vanilla_Modified_Text)' : undefined,
        }
        bars.push({
          ...more,
          id,
          row,
          start,
          end,
          label: name,
          color: colorOf(type),
          selected: selection.ids.includes(id),
          primary: selection.ids.length > 1 && selection.ids[0] === id,
          // As the events of an imported animation
          ...(type === 795 ? { locked: true } : { edit: { move: true, start: true, end: true } }),
        })
      }
    }
    return { rows, bars }
  })

  function change(events: readonly Event[], drag: Drag): readonly Event[] {
    // Its press may have been refused, and then something else would go along
    if (!selection.ids.includes(drag.id as number)) return events
    const first = extentOf(events).start
    return events.map((event) => {
      if (!selection.ids.includes(event.id) || drag.kind === 'scale') return event
      const { start, end } = event
      const { by } = drag
      if (drag.kind === 'move') return { ...event, start: start + by, end: end === null ? null : end + by }
      if (drag.kind === 'end')
        return end === null ? event : { ...event, end: Math.max(end + by, Math.min(start + 1, end)) }
      // Each one stops by itself at the start of the timeline
      const next = Math.max(start + by, first)
      return { ...event, start: end === null ? next : Math.min(next, Math.max(end - 1, start)) }
    })
  }

  // The editor

  let timeline: ReturnType<typeof Timeline>
  const target = { animation: 3000 }
  const live = latest((drag: Drag) => graph.live((events) => change(events, drag)))

  const bands: Band[] = [
    { from: -Infinity, to: 0, color: 'var(--timeline-outside)', over: true },
    { from: LENGTH, to: Infinity, color: 'var(--timeline-outside)', over: true },
    { from: 0, to: 0, edge: 'var(--kit-text)', over: true },
    { from: LENGTH, to: LENGTH, edge: 'var(--kit-text)', over: true },
  ]

  /** Nothing goes further back than what was seen at the press, and what is moved stops as one. */
  const limit = (drag: Drag, { selected, extent: { start } }: Before): Drag =>
    drag.kind === 'move' ? { ...drag, by: clampGroup(drag.by, selected, { start, end: Infinity }) } : drag

  const select = (ids: readonly number[]) => void selection.set(ids)
  const visible = () =>
    lanes.bars
      .map(({ id, row, start, end }) => ({ id, row, start, end: end ?? extent.end }))
      .filter(({ id }) => id !== 15)

  function fitSelection() {
    const chosen = graph.now.filter(({ id }) => selection.ids.includes(id))
    if (!chosen.length) return
    const end = Math.max(...chosen.map(({ end }) => end ?? extent.end))
    timeline.fit({ start: Math.min(...chosen.map(({ start }) => start)), end }, 1)
  }

  function menu(hit: Hit): MenuItem[] {
    if (hit.on === 'bar' && !hit.bar.locked) {
      return [
        {
          label: t('TAE_GraphWindow_Delete_Event'),
          shortcut: 'Delete',
          onselect: () => void graph.edit((events) => events.filter(({ id }) => !selection.ids.includes(id))),
        },
        '-',
        { label: t('TAE_GraphWindow_Select_All'), onselect: () => select(visible().map(({ id }) => id as number)) },
      ]
    }
    if (hit.on === 'track' || hit.on === 'below') {
      const add = () => {
        const start = Math.max(Math.round(hit.at), 0)
        const id = Math.max(...graph.now.map(({ id }) => id)) + 1
        void graph.edit((events) => [...events, event(id, 1, start, start + 10)])
        select([id])
      }
      return [{ label: t('TAE_GraphWindow_Add_Event'), onselect: add }]
    }
    if (hit.on !== 'label') return []
    const { type } = lanes.rows[hit.row]!
    const events = graph.now.filter((event) => event.type === type)
    const small = collapsed.includes(type)
    return [
      { heading: `[${type}] ${NAMES[type]}` },
      {
        label: t('TAE_GraphWindow_Track_Select_All', events.length),
        onselect: () => select(events.map(({ id }) => id)),
      },
      {
        label: t(small ? 'TAE_GraphWindow_Track_Expand' : 'TAE_GraphWindow_Track_Collapse'),
        onselect: () => (collapsed = small ? collapsed.filter((other) => other !== type) : [...collapsed, type]),
      },
    ]
  }

  const frames = (value: number) => String(Math.round(value * 100) / 100)
</script>

<Toolbar label="Time Act">
  <IconButton icon="StepBackward" label={t('TAE_GraphWindow_To_Start_TT')} onclick={() => void player.seek(0)} />
  <IconButton
    icon={player.playing ? 'Pause' : 'Play'}
    label={t(player.playing ? 'TAE_GraphWindow_Pause' : 'TAE_GraphWindow_Play')}
    onclick={player.toggle}
  />
  <IconButton icon="Minus" label="-" onclick={() => timeline.zoom(1 / 1.25)} />
  <IconButton icon="Plus" label="+" tip={t('TAE_GraphWindow_Zoom_TT')} onclick={() => timeline.zoom(1.25)} />
  <IconButton icon="Expand" label={t('TAE_GraphWindow_Zoom_Fit_TT')} onclick={() => timeline.fit()} />
  <IconButton icon="Crosshairs" label={t('TAE_GraphWindow_Zoom_Selection_TT')} onclick={fitSelection} />
  <IconButton icon="Undo" label="Undo" onclick={() => void graph.undo()} />
  <span class="text">{t('TAE_GraphWindow_Frame', Math.round(player.at))}</span>
</Toolbar>
<Timeline
  bind:this={timeline}
  {target}
  label="Time Act Events"
  rows={lanes.rows}
  bars={lanes.bars}
  {bands}
  {extent}
  {seekable}
  playhead={player.at}
  playing={player.playing}
  viewKey="3000"
  frameWidth={10 / 14}
  gutter={14}
  gesture={({ alt }) => ({ exact: alt })}
  {limit}
  onpick={(pick) => selection.pick(pick, visible)}
  ondrag={live.call}
  oncommit={(drag, { animation }) => {
    live.clear()
    log(`Time Act ${animation}: ${JSON.stringify(drag)}`)
    return graph.edit((events) => change(events, drag))
  }}
  oncancel={() => {
    live.clear()
    return graph.cancel()
  }}
  onseek={(at) => void player.seek(at)}
  actions={{
    play: player.toggle,
    step: (by) => void player.step(by),
    start: () => void player.seek(0),
    end: () => void player.seek(LENGTH),
  }}
  nudge={() => selection.ids[0]}
  oncontext={(hit) => {
    // In this editor a right click beside the events drops the selection
    if (hit.on === 'track' || hit.on === 'below') select([])
  }}
  {menu}
  tip={(hit) => (hit.on === 'bar' ? hit.bar.label : undefined)}
  readout={(drag) => {
    if (drag.kind === 'scale' || drag.kind === 'pin' || drag.kind === 'range') return undefined
    const event = graph.now.find(({ id }) => id === drag.id)
    return event && `${frames(event.start)} – ${event.end === null ? '' : frames(event.end)}`
  }}
/>

<style>
  .text {
    align-self: center;
    margin-left: 0.4rem;
  }
</style>
