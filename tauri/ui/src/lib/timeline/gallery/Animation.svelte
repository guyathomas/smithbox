<!-- The Animation Editor's timeline: keys in a row for each bone and one for all, which move, scale and copy; events that are
     only there to be seen; a range; and a curve under it on the same axis. -->
<script lang="ts">
  import { IconButton, t, Toolbar, type MenuItem } from '$lib/kit'
  import {
    clampGroup,
    roundEven,
    Timeline,
    type Axis,
    type Bar,
    type Before,
    type Drag,
    type Dragged,
    type Hit,
    type Mark,
    type Row,
    type Span,
  } from '..'
  import { documentOf, playerOf, refusal, selectionOf } from './rust.svelte'

  interface Key {
    id: number
    bone: number
    at: number
    hold: boolean
  }

  const { log }: { log: (text: string) => void } = $props()

  const BONES = [t('ANIM_Bones_Root'), 'Pelvis', 'Spine', 'Head', 'L_UpperArm', 'R_UpperArm']
  const LAST = 180
  const GOLD = 'rgb(255 199 41)'

  // Rust

  const clip = documentOf<readonly Key[]>(
    BONES.flatMap((_, bone) =>
      Array.from({ length: 5 + bone }, (_, at) => ({
        id: bone * 100 + at,
        bone,
        at: Math.round((at * LAST) / (4 + bone)),
        hold: (bone + at) % 5 === 2,
      })),
    ),
  )
  const selection = selectionOf()
  const everything: Span = { start: 0, end: LAST }
  const player = playerOf(() => everything)
  let active = $state(3)

  const rows = $derived<Row[]>([
    { id: 'active', label: BONES[active]! },
    { id: 'all', label: t('ANIM_Timeline_Row_All'), tone: 'dull' },
    ...BONES.map((label, bone): Row => ({ id: `bone ${bone}`, label, tone: bone === active ? 'active' : undefined })),
    { id: 'events 0', label: '', empty: 'scrub' },
    { id: 'events 1', label: '', empty: 'scrub' },
  ])

  /** The keys of a row, those at the same frame as one mark. A key is known by its row and frame: it has no other name. */
  function marksOf(row: number, keys: readonly Key[], look: Pick<Mark, 'color' | 'size'>): (Mark & { keys: Key[] })[] {
    const frames = new Map<number, Key[]>()
    for (const key of keys) frames.set(key.at, [...(frames.get(key.at) ?? []), key])
    return [...frames].map(([at, keys]) => {
      const chosen = keys.filter(({ id }) => selection.ids.includes(id)).length
      return {
        ...look,
        id: `${row}/${at}`,
        row,
        at,
        keys,
        shape: keys.every(({ hold }) => hold) ? 'square' : 'diamond',
        selected: chosen === keys.length || (chosen > 0 && 'some'),
      }
    })
  }

  const marks = $derived([
    ...marksOf(
      0,
      clip.now.filter(({ bone }) => bone === active),
      { color: GOLD, size: 5 / 14 },
    ),
    ...marksOf(1, clip.now, { color: 'var(--kit-muted)', size: 3.5 / 14 }),
    ...BONES.flatMap((_, bone) =>
      marksOf(
        2 + bone,
        clip.now.filter((key) => key.bone === bone),
        {
          color: bone === active ? GOLD : 'var(--kit-text)',
        },
      ),
    ),
  ])

  /** One that begins after the last frame is seen as a sliver at the end. */
  const event = (id: string, row: number, start: number, end: number | null, color = 'rgb(77 96 140)') => ({
    id,
    row: 2 + BONES.length + row,
    start: Math.min(start, LAST - 0.01),
    end,
    label: id,
    color,
    locked: true,
    outline: start > LAST ? 'var(--ImGui_Warning_Text_Color)' : undefined,
    at: start,
  })
  const events = [
    event('[0] JumpTable', 0, 0, 62.4),
    event('[1] AttackBehavior', 0, 70, 84),
    event('[96] SpawnOneShotFFX', 1, 71, 72, 'rgb(78 140 77)'),
    event('[128] PlaySound_CenterBody', 1, 120, null, 'rgb(140 118 77)'),
    event('[16] Blend', 0, 200, 210),
  ]

  function change(keys: readonly Key[], drag: Drag): readonly Key[] {
    if (drag.kind !== 'move' && drag.kind !== 'scale') return keys
    // Its press may have been refused. An id that is unknown is from before the last edit: it is made of the frame
    if (marks.find(({ id }) => id === drag.id)?.selected === false) return keys
    const to = (at: number) => {
      const next = drag.kind === 'move' ? at + drag.by : roundEven(drag.pivot + (at - drag.pivot) * drag.factor)
      return Math.min(Math.max(next, 0), LAST)
    }
    const dragged = keys.filter(({ id }) => selection.ids.includes(id)).map((key) => ({ ...key, at: to(key.at) }))
    const taken = new Set(dragged.map(({ bone, at }) => `${bone}/${at}`))
    if (taken.size < dragged.length) throw refusal(t('ANIM_Timeline_Scale_Collision', BONES[dragged[0]!.bone]))
    const free = (key: Key) => !taken.has(`${key.bone}/${key.at}`)
    if (!drag.copy) return [...keys.filter((key) => !selection.ids.includes(key.id) && free(key)), ...dragged]
    const next = Math.max(...keys.map(({ id }) => id)) + 1
    const copies = dragged.map((key, at) => ({ ...key, id: next + at }))
    void selection.set(copies.map(({ id }) => id))
    return [...keys.filter(free), ...copies]
  }

  // The editor

  let timeline: ReturnType<typeof Timeline>
  let range = $state.raw<Span>()

  const pickable = () =>
    marks.map(({ id, row, at, keys }) => ({ id, row, start: at, end: at, ids: keys.map(({ id }) => id) }))
  const limit = (drag: Drag, { selected }: Before): Drag =>
    drag.kind === 'move' ? { ...drag, by: clampGroup(drag.by, selected, everything) } : drag

  /** A mark that is selected: any will do for the arrow keys. */
  const chosen = () => marks.find(({ selected }) => selected === true)?.id

  function menu(hit: Hit): MenuItem[] {
    if (hit.on !== 'mark') return []
    const count = hit.selected ? selection.ids.length : marks.find(({ id }) => id === hit.mark.id)!.keys.length
    return [
      { heading: t('ANIM_Timeline_Selected_Keys', count) },
      {
        label: t('ANIM_Timeline_Keys_Delete'),
        shortcut: 'Delete',
        onselect: () => void clip.edit((keys) => keys.filter(({ id }) => !selection.ids.includes(id))),
      },
    ]
  }

  function tip(hit: Hit): string | undefined {
    if (hit.on === 'mark') {
      const { keys } = marks.find(({ id }) => id === hit.mark.id)!
      const what = keys.length > 1 ? t('ANIM_Timeline_Key_Count', keys.length) : BONES[keys[0]!.bone]
      return t('ANIM_Timeline_Hover_Key', what, hit.mark.at)
    }
    if (hit.on === 'bar') {
      const { label, at, end } = events.find(({ id }) => id === hit.bar.id)!
      return t('ANIM_Timeline_Event_Hover', label, at, end ?? t('ANIM_Timeline_Event_Open_End'))
    }
    return undefined
  }

  function readout(drag: Dragged): string | undefined {
    if (drag.kind === 'move') return `${drag.by > 0 ? '+' : ''}${drag.by}`
    if (drag.kind === 'scale') return `× ${Math.round(drag.factor * 100) / 100}`
    if (drag.kind !== 'range') return undefined
    const { start, end } = drag.range
    return t('ANIM_Timeline_Range', start, end, end - start)
  }

  const valueOf = (at: number) => Math.sin(at / 14 + active) * Math.cos(at / 50)
  /** A point for each frame that is seen, and one more on both sides. */
  function curve({ view, toX }: Axis): string {
    const first = Math.max(Math.floor(view.start) - 1, 0)
    const last = Math.min(Math.ceil(view.start + view.span) + 1, LAST)
    return Array.from(
      { length: last - first + 1 },
      (_, at) => `${toX(first + at)},${50 - 40 * valueOf(first + at)}`,
    ).join(' ')
  }
</script>

<Toolbar label="Animation">
  <IconButton icon="FastBackward" label={t('ANIM_Timeline_First')} onclick={() => void player.seek(0)} />
  <IconButton icon="StepBackward" label={t('ANIM_Timeline_Step_Back')} onclick={() => void player.step(-1)} />
  <IconButton icon={player.playing ? 'Pause' : 'Play'} label={t('ANIM_Timeline_Play_TT')} onclick={player.toggle} />
  <IconButton icon="StepForward" label={t('ANIM_Timeline_Step_Forward')} onclick={() => void player.step(1)} />
  <IconButton icon="FastForward" label={t('ANIM_Timeline_Last')} onclick={() => void player.seek(LAST)} />
  <IconButton icon="Expand" label={t('ANIM_Timeline_Fit_TT')} onclick={() => timeline.fit()} />
  <IconButton icon="Undo" label="Undo" onclick={() => void clip.undo()} />
  <span class="text">
    {t('ANIM_Timeline_Position', Math.round(player.at), LAST, (player.at / 30).toFixed(2), (LAST / 30).toFixed(2))}
    {#if range}&nbsp; {t('ANIM_Timeline_Range', range.start, range.end, range.end - range.start)}{/if}
  </span>
</Toolbar>
<Timeline
  bind:this={timeline}
  target="a000_003000"
  label="Animation"
  {rows}
  bars={events}
  {marks}
  {range}
  extent={everything}
  seekable={everything}
  playhead={player.at}
  playing={player.playing}
  tickSteps={[1, 2, 5, 10, 15, 30, 60, 120, 300, 600]}
  gutter={9}
  rowHeight={1.3}
  wheel="zoom"
  boxBy="centre"
  gesture={({ shift, alt }) => ({ kind: shift ? 'scale' : undefined, copy: alt })}
  {limit}
  onpick={(pick) => selection.pick(pick, pickable)}
  onclick={(hit) => {
    // A click on a key goes to it, and one beside the keys to that frame
    if (hit.on === 'mark') void player.seek(hit.mark.at)
    if (hit.on === 'track') void player.seek(roundEven(hit.at))
  }}
  oncommit={(drag, target) => {
    log(`${target}: ${JSON.stringify(drag)}`)
    return clip.edit((keys) => change(keys, drag))
  }}
  onseek={(at) => void player.seek(at)}
  onrange={(next) => (range = next)}
  onlabel={(row) => {
    if (row >= 2 && row < 2 + BONES.length) active = row - 2
  }}
  actions={{ play: player.toggle, step: (by) => void player.step(by), start: () => timeline.fit() }}
  nudge={({ alt }) => (alt ? chosen() : undefined)}
  {menu}
  {tip}
  {readout}
  --timeline-playhead="var(--ImGui_Input_CheckMark)"
>
  {#snippet below(axis, left)}
    <!-- Heights in percent, and lines that keep their width -->
    <svg style:left="{left}px" style:width="{axis.width}px" viewBox="0 0 {axis.width} 100" preserveAspectRatio="none">
      <line x1="0" x2={axis.width} y1="50" y2="50" />
      <polyline points={curve(axis)} />
    </svg>
    <span class="value">{BONES[active]}</span>
  {/snippet}
</Timeline>

<style>
  .text {
    align-self: center;
    margin-left: 0.4rem;
  }

  svg {
    position: absolute;
    height: 100%;
  }

  line,
  polyline {
    fill: none;
    vector-effect: non-scaling-stroke;
  }

  line {
    stroke: var(--ImGui_Border);
  }

  polyline {
    stroke: rgb(255 199 41);
    stroke-width: 1.5;
  }

  .value {
    position: absolute;
    left: 4px;
    color: var(--kit-muted);
  }
</style>
