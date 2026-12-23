<!-- The Cutscene Editor's timeline: the cut's timelines as a tree, one event at a time, whose end can be dragged but not its
     start, camera keys on its bar, and the end of the cut as a pin. Times are cells: the last frame is one before the end. -->
<script lang="ts">
  import { Checkbox, IconButton, latest, Popup, t, Toolbar, type Anchor, type MenuItem } from '$lib/kit'
  import { clampGroup, Timeline, type Bar, type Before, type Drag, type Hit, type Row } from '..'
  import { documentOf, playerOf, selectionOf } from './rust.svelte'

  interface Event {
    id: number
    line: number
    name: string
    start: number
    length: number
    color: string
    keys?: number[]
  }
  interface Line {
    id: number
    parent?: number
    name: string
  }

  const { log }: { log: (text: string) => void } = $props()

  const FPS = 30
  const COLORS = {
    model: 'rgb(35% 65% 100% / 0.75)',
    camera: 'rgb(100% 60% 20% / 0.75)',
    animation: 'rgb(75% 75% 75% / 0.75)',
    subtitle: 'rgb(95% 90% 45% / 0.75)',
    sound: 'rgb(80% 45% 95% / 0.75)',
    light: 'rgb(100% 85% 35% / 0.75)',
  }

  // Rust

  const lines: Line[] = [
    { id: 0, name: 'c2120_0000  [Model]' },
    { id: 1, parent: 0, name: 'a000_001020  [Animation]' },
    { id: 2, parent: 0, name: 'Light_01  [Light]' },
    { id: 3, name: 'camera_01  [Camera]' },
    { id: 4, name: 'c0000_0000  [Model]' },
    { id: 5, parent: 4, name: 'a000_001021  [Animation]' },
    { id: 6, parent: 5, name: 'SFX_620211  [SFX]' },
    { id: 7, name: 'Text_1200  [Subtitle]' },
    ...Array.from({ length: 12 }, (_, at) => ({ id: 8 + at, name: `s1200${at + 10}  [Sound]` })),
  ]
  const cut = documentOf({
    frames: 421,
    events: [
      { id: 0, line: 0, name: 'c2120_0000', start: 0, length: 421, color: COLORS.model },
      { id: 1, line: 1, name: 'a000_001020', start: 0, length: 300, color: COLORS.animation },
      { id: 2, line: 2, name: 'Light_01', start: 90, length: 200, color: COLORS.light },
      {
        id: 3,
        line: 3,
        name: 'camera_01',
        start: 0,
        length: 421,
        color: COLORS.camera,
        keys: [0, 60, 75, 180, 300, 420],
      },
      { id: 4, line: 4, name: 'c0000_0000', start: 30, length: 391, color: COLORS.model },
      { id: 5, line: 5, name: 'a000_001021', start: 30, length: 391, color: COLORS.animation },
      { id: 6, line: 6, name: 'SFX_620211', start: 200, length: 1, color: COLORS.sound },
      { id: 7, line: 7, name: 'Text_1200', start: 45, length: 75, color: COLORS.subtitle },
      { id: 8, line: 7, name: 'Text_1201', start: 130, length: 60, color: COLORS.subtitle },
      ...Array.from({ length: 12 }, (_, at) => ({
        id: 9 + at,
        line: 8 + at,
        name: `s1200${at + 10}`,
        start: at * 30,
        length: 45,
        color: COLORS.sound,
      })),
    ] as Event[],
  })
  const selection = selectionOf()
  const seekable = $derived({ start: 0, end: cut.now.frames - 1 })
  const player = playerOf(() => seekable, FPS)

  const change = (drag: Drag) => (data: typeof cut.now) => ({
    ...data,
    events: data.events.map((event) => {
      // Only that one is selected, or its press was refused
      if (event.id !== drag.id || !selection.ids.includes(event.id)) return event
      if (drag.kind === 'move') return { ...event, start: Math.max(event.start + drag.by, 0) }
      return drag.kind === 'end' ? { ...event, length: Math.max(event.length + drag.by, 1) } : event
    }),
  })

  // The editor

  let closed = $state.raw<readonly number[]>([])
  let zooms = $state(false)

  const tree = $derived.by(() => {
    const rows: (Row & { line: number })[] = []
    const add = (parent: number | undefined, depth: number) => {
      for (const { id, name } of lines.filter((line) => line.parent === parent)) {
        const inside = lines.some((line) => line.parent === id)
        const open = !closed.includes(id)
        const active = cut.now.events.some((event) => event.line === id && selection.ids.includes(event.id))
        rows.push({
          id: String(id),
          line: id,
          label: name,
          depth,
          open: inside ? open : undefined,
          empty: 'scrub',
          tone: active ? 'active' : undefined,
        })
        if (inside && open) add(id, depth + 1)
      }
    }
    add(undefined, 0)
    return rows
  })
  const bars = $derived(
    cut.now.events.flatMap(({ id, line, start, length, color, keys }): Bar[] => {
      const row = tree.findIndex((row) => row.line === line)
      if (row < 0) return []
      const own = { id, row, start, end: start + length, color, selected: selection.ids.includes(id) }
      return [{ ...own, edit: { move: true, end: true }, points: keys?.map((at) => start + at) }]
    }),
  )

  const live = latest((drag: Drag) => cut.live(change(drag)))
  /** It has to begin before the cut ends: later it could not be taken hold of again. */
  const limit = (drag: Drag, { selected: { start } }: Before): Drag =>
    drag.kind === 'move' ? { ...drag, by: clampGroup(drag.by, { start, end: start }, seekable) } : drag

  function menu(hit: Hit): MenuItem[] {
    if (hit.on !== 'bar') return []
    const remove = (data: typeof cut.now) => ({ ...data, events: data.events.filter(({ id }) => id !== hit.bar.id) })
    return [
      {
        label: t('CUTSCENE_Timeline_Delete'),
        tip: t('CUTSCENE_Timeline_Delete_TT'),
        shortcut: 'Delete',
        onselect: () => void cut.edit(remove),
      },
    ]
  }

  let adding = $state.raw<{ at: Anchor; text: string }>()

  const seconds = (frames: number) => (frames / FPS).toFixed(2)
</script>

<Toolbar label="Cutscene">
  <IconButton icon="FastBackward" label={t('CUTSCENE_Timeline_Restart_TT')} onclick={() => void player.seek(0)} />
  <IconButton
    icon={player.playing ? 'Pause' : 'Play'}
    label={t(player.playing ? 'CUTSCENE_Timeline_Pause_TT' : 'CUTSCENE_Timeline_Play_TT')}
    onclick={player.toggle}
  />
  <IconButton icon="Undo" label="Undo" onclick={() => void cut.undo()} />
  <Checkbox checked={zooms} onchange={(on) => (zooms = on)}>The wheel zooms</Checkbox>
  <span class="text">
    {t(
      'CUTSCENE_Timeline_Frame',
      Math.floor(player.at),
      cut.now.frames - 1,
      player.at / FPS,
      (cut.now.frames - 1) / FPS,
    )}
  </span>
</Toolbar>
<Timeline
  target={{ cut: 'cut0010' }}
  label="Cutscene"
  rows={tree}
  {bars}
  pins={[{ id: 'end', at: cut.now.frames, least: 2 }]}
  extent={{ start: 0, end: cut.now.frames }}
  {seekable}
  playhead={player.at}
  playing={player.playing}
  viewKey="cut0010"
  tickLabel={(at) => `${Math.round(at / FPS)}s`}
  tickSteps={[1, 2, 5, 10, 30, 60].map((seconds) => seconds * FPS)}
  gutter={17}
  wheel={zooms ? 'zoom' : 'rows'}
  snapSeek={false}
  single
  {limit}
  onpick={(pick) => {
    if ('id' in pick) return selection.set([pick.id as number])
  }}
  ondrag={live.call}
  oncommit={(drag, { cut: name }) => {
    live.clear()
    log(`${name}: ${JSON.stringify(drag)}`)
    return cut.edit(change(drag))
  }}
  oncancel={() => {
    live.clear()
    return cut.cancel()
  }}
  --timeline-playhead="var(--ImGui_Input_CheckMark)"
  onseek={(at) => void player.seek(at)}
  onpin={(_, frames, { cut: name }) => {
    // The editor opens its dialog here
    log(`${name}: ${t('CUTSCENE_Length_Title')} ${frames}`)
    void cut.edit((data) => ({ ...data, frames }))
  }}
  onfold={(row, open) => {
    const { line } = tree[row]!
    closed = open ? closed.filter((other) => other !== line) : [...closed, line]
  }}
  actions={{ play: player.toggle, step: (by) => void player.step(by) }}
  oncontext={(hit, { x, y }) => {
    if (hit.on !== 'track') return false
    const { line } = tree[hit.row]!
    const text = t('CUTSCENE_Timeline_Add_Under', line, Math.round(hit.at))
    adding = { at: { left: x, right: x, top: y, bottom: y }, text }
    return true
  }}
  {menu}
  tip={(hit) => {
    if (hit.on === 'ruler' && hit.pin) return t('CUTSCENE_Length_Drag_TT')
    if (hit.on !== 'bar') return undefined
    const { id, name, start, length } = cut.now.events.find((event) => event.id === hit.bar.id)!
    return t('CUTSCENE_Timeline_Event_TT', name, id, start, start + length)
  }}
  readout={(drag) => {
    if (drag.kind === 'pin') return t('CUTSCENE_Length_Drag_Frames', drag.at, seconds(drag.at - 1), cut.now.frames)
    const event = drag.kind !== 'range' && cut.now.events.find(({ id }) => id === drag.id)
    return event ? `${event.start} – ${event.start + event.length}` : undefined
  }}
/>
<Popup bind:open={() => !!adding, () => (adding = undefined)} anchor={adding?.at}>
  <div class="adding">{adding?.text}</div>
</Popup>

<style>
  .text {
    align-self: center;
    margin-left: 0.4rem;
  }

  .adding {
    padding: 0.4rem 0.6rem;
  }
</style>
