<!-- The events of the cut under its timelines, and the clock that plays it (`CutsceneTimelineView.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import {
    Button,
    EmptyState,
    ErrorPanel,
    IconButton,
    Menu,
    RangeField,
    t,
    Toolbar,
    tooltip,
    type Anchor,
    type MenuItem,
  } from '$lib/kit'
  import { defineShortcuts, keyText, settingsOf } from '$lib/shell'
  import { clampGroup, Timeline, type Before, type Drag, type Hit } from '$lib/timeline'
  import type { TimelineRow } from '../../../bindings/contract'
  import type { CutsceneTimeline } from '../../../bindings/ed-cutscene/ui'
  import AddEvent from './AddEvent.svelte'
  import LengthDialog from './LengthDialog.svelte'
  import { settingKeys, timelineCog } from './menus'
  import { usePlayer } from './player.svelte'
  import { run, useCutscenes } from './shared.svelte'

  const cutscenes = useCutscenes()
  const { api, view, ofView } = cutscenes
  const panel = $derived(cutscenes.panel)
  const shown = $derived(panel?.cutscene ?? undefined)
  const settings = settingsOf(settingKeys)
  const answer = resource(() => api.call('cutscene/timeline', ofView()), { outdated: cutscenes.outdated })
  const graph = $derived(answer.value?.cut == null ? undefined : answer.value)
  const cut = $derived(graph?.cut ?? null)
  const last = $derived(Math.max((graph?.frames ?? 1) - 1, 0))
  const framerate = $derived(graph?.framerate ?? 30)

  // The clock

  const clock = cutscenes.clock
  usePlayer(
    clock,
    () => ({
      loop: settings.values.CutsceneEditor_Loop ?? true,
      speed: settings.values.CutsceneEditor_Playback_Speed ?? 1,
      through: settings.values.CutsceneEditor_Continue_To_Next_Cut ?? false,
    }),
    () => {
      const now = panel?.cut
      const next = now?.next ?? (settings.values.CutsceneEditor_Loop ? now?.first : undefined)
      if (next == null) return undefined
      if (next === now?.id) return null
      const shown = api.call('cutscene/view/select-cut', { ...ofView(), cut: next })
      run(shown)
      return shown
    },
  )
  const frame = $derived(Math.floor(clock.at))
  const seconds = (frames: number) => frames / framerate

  const camera = $derived.by(() => {
    const cameras = graph?.cameras ?? []
    const now = cameras.find(({ spans }) => spans.some(([from, to]) => frame >= from && frame < to)) ?? cameras[0]
    if (!now) return undefined
    const fov = now.fovs[Math.min(frame, now.fovs.length - 1)]
    return fov == null ? now.name : t('CUTSCENE_Timeline_Camera_Fov', now.name, fov)
  })

  // Editing

  const chosen = () => graph?.event ?? undefined
  const duplicate = (withResource: boolean) => {
    const event = chosen()
    if (event === undefined) return false
    run(api.call('cutscene/events/duplicate', { ...ofView(), event, withResource }))
  }
  const remove = () => {
    const event = chosen()
    if (event === undefined) return false
    run(api.call('cutscene/events/delete', { ...ofView(), event }))
  }
  const context = 'cutscene/timeline'
  defineShortcuts([
    { id: 'Duplicate', context, run: () => duplicate(false) },
    { id: 'Delete', context, run: remove },
    {
      id: 'CutsceneEditor_Deselect',
      context,
      run: () => {
        if (panel?.event == null && panel?.placement == null) return false
        run(api.call('cutscene/view/deselect', { ...ofView(), step: true }))
      },
    },
  ])

  let addButton = $state<HTMLButtonElement>()
  let adding = $state.raw<{
    anchor: HTMLElement | Anchor
    frame: number
    under: { id: number; place: number } | null
  }>()
  const addAtPlayhead = () => {
    if (addButton && graph) adding = { anchor: addButton, frame, under: graph.timeline }
  }
  $effect(() => {
    void cut
    adding = undefined
  })

  /** The length that the end of the cut was dragged to. */
  let resizing = $state.raw<{ cutscene: number; cut: NonNullable<NonNullable<typeof panel>['cut']>; frames: number }>()

  // The timeline

  const target = $derived({ cut })
  const seekable = $derived({ start: 0, end: last })
  let closed = $state.raw<readonly number[]>([])

  /** The rows, without those that are folded away. `at` is the place of each in the whole. */
  const tree = $derived.by(() => {
    const rows: (TimelineRow & { at: number })[] = []
    let hiddenUnder: number | undefined
    for (const [at, row] of (graph?.rows ?? []).entries()) {
      const depth = row.depth ?? 0
      if (hiddenUnder !== undefined && depth > hiddenUnder) continue
      hiddenUnder = undefined
      const id = graph!.timelines[at]!.id
      const isParent = (graph!.rows[at + 1]?.depth ?? 0) > depth
      const open = !closed.includes(id)
      if (isParent && !open) hiddenUnder = depth
      rows.push({
        ...row,
        at,
        depth,
        ...(isParent && { open }),
        ...(id === graph!.timeline?.id && { tone: 'active' as const }),
      })
    }
    return rows
  })
  const bars = $derived(
    (graph?.bars ?? []).flatMap((bar) => {
      const row = tree.findIndex(({ at }) => at === bar.row)
      return row < 0 ? [] : [{ ...bar, row }]
    }),
  )
  const pins = $derived([{ id: 'end', at: graph?.frames ?? 0, least: 2 }])

  /** It has to begin before the cut ends: later it could not be taken hold of again. */
  const limit = (drag: Drag, { selected: { start } }: Before): Drag =>
    drag.kind === 'move' ? { ...drag, by: clampGroup(drag.by, { start, end: start }, seekable) } : drag

  function readout(id: unknown, by: { start: number; end: number }) {
    const bar = graph?.bars.find((bar) => bar.id === id)
    return bar?.end == null ? undefined : `${bar.start + by.start} – ${bar.end + by.end}`
  }

  const eventOf = (hit: Hit) => (hit.on === 'bar' ? graph?.events.find(({ id }) => id === hit.bar.id) : undefined)

  function menu(hit: Hit): MenuItem[] {
    const event = eventOf(hit)
    if (!event) return []
    return [
      {
        label: t('CUTSCENE_Timeline_Duplicate'),
        tip: t('CUTSCENE_Timeline_Duplicate_TT'),
        shortcut: keyText('Duplicate'),
        onselect: () => void duplicate(false),
      },
      {
        label: t('CUTSCENE_Timeline_Duplicate_New_Resource'),
        tip: t('CUTSCENE_Timeline_Duplicate_New_Resource_TT'),
        disabled: !event.canCopy,
        onselect: () => void duplicate(true),
      },
      '-',
      {
        label: t('CUTSCENE_Timeline_Delete'),
        tip: t('CUTSCENE_Timeline_Delete_TT'),
        shortcut: keyText('Delete'),
        danger: true,
        onselect: () => void remove(),
      },
    ]
  }

  /** Beside the events: what can be added there. */
  function oncontext(hit: Hit, { x, y }: { x: number; y: number }) {
    if (!graph || (hit.on !== 'track' && hit.on !== 'below' && hit.on !== 'label')) return false
    const row = hit.on === 'below' ? undefined : tree[hit.row]
    const at = hit.on === 'label' ? frame : Math.min(Math.max(Math.round(hit.at), 0), last)
    const under = row ? graph.timelines[row.at]! : null
    adding = { anchor: { left: x, right: x, top: y, bottom: y }, frame: at, under }
    return true
  }

  function tip(hit: Hit, graph: CutsceneTimeline) {
    if (hit.on === 'ruler' && hit.pin) return t('CUTSCENE_Length_Drag_TT')
    const event = eventOf(hit)
    const bar = event && graph.bars.find(({ id }) => id === event.id)
    return bar ? t('CUTSCENE_Timeline_Event_TT', event.name, event.number, bar.start, bar.end ?? bar.start) : undefined
  }

  const toggle = (
    key: 'CutsceneEditor_Loop' | 'CutsceneEditor_Continue_To_Next_Cut' | 'CutsceneEditor_Look_Through_Camera',
  ) => settings.set({ [key]: !settings.values[key] })
</script>

{#if answer.error && !answer.value}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if shown?.error}
  <ErrorPanel error={shown.error} />
{:else if panel && !shown}
  <EmptyState title={t('CUTSCENE_Timeline_Nothing_Selected')} />
{:else if shown && !shown.isRead}
  <EmptyState title={t('CUTSCENE_Timeline_Building', shown.name)} />
{:else if graph}
  <div class="panel">
    <Toolbar label={t('CUTSCENE_Window_Timeline')}>
      <Menu
        icon="Cogs"
        label={t('EDITOR_CogMenu_TT')}
        items={() => timelineCog(settings, true, () => setTimeout(addAtPlayhead))}
      />
      <IconButton
        icon={clock.playing ? 'Pause' : 'Play'}
        label={t(clock.playing ? 'CUTSCENE_Timeline_Pause' : 'CUTSCENE_Timeline_Play')}
        tip={t(clock.playing ? 'CUTSCENE_Timeline_Pause_TT' : 'CUTSCENE_Timeline_Play_TT')}
        onclick={clock.toggle}
      />
      <IconButton icon="FastBackward" label={t('CUTSCENE_Timeline_Restart_TT')} onclick={() => void (clock.at = 0)} />
      <IconButton icon="StepBackward" label={t('CUTSCENE_Timeline_Step_Back_TT')} onclick={() => clock.step(-1)} />
      <IconButton icon="StepForward" label={t('CUTSCENE_Timeline_Step_Forward_TT')} onclick={() => clock.step(1)} />
      <input
        type="range"
        class="frames"
        min="0"
        max={last}
        step="1"
        value={frame}
        aria-label={t('CUTSCENE_Properties_Frames')}
        oninput={(event) => void (clock.at = event.currentTarget.valueAsNumber)}
      />
      <span class="text">
        {t('CUTSCENE_Timeline_Frame', frame, last, seconds(clock.at), seconds(last))}
      </span>
      <div class="speed" {@attach tooltip(t('CUTSCENE_Timeline_Speed_TT'))}>
        <RangeField
          value={settings.values.CutsceneEditor_Playback_Speed ?? 1}
          range={{ min: 0.05, max: 4, step: 0.01, perUnit: 100 }}
          label={t('CUTSCENE_Timeline_Speed_TT')}
          onchange={(speed) => settings.set({ CutsceneEditor_Playback_Speed: speed })}
          live
          bare
        />
      </div>
      <Button
        bind:element={addButton}
        icon="Plus"
        tip={t('CUTSCENE_Timeline_Add_Event_TT')}
        onclick={() => (adding ? (adding = undefined) : addAtPlayhead())}
      >
        {t('CUTSCENE_Timeline_Add_Event')}
      </Button>
      <IconButton
        icon="Repeat"
        label={t('CUTSCENE_Timeline_Loop')}
        tip={t('CUTSCENE_Timeline_Loop_TT')}
        pressed={settings.values.CutsceneEditor_Loop ?? true}
        onclick={() => toggle('CutsceneEditor_Loop')}
      />
      <IconButton
        icon="FastForward"
        label={t('CUTSCENE_Timeline_Next_Cut')}
        tip={t('CUTSCENE_Timeline_Next_Cut_TT')}
        pressed={settings.values.CutsceneEditor_Continue_To_Next_Cut ?? false}
        onclick={() => toggle('CutsceneEditor_Continue_To_Next_Cut')}
      />
      <IconButton
        icon="VideoCamera"
        label={t('CUTSCENE_Timeline_Look_Through')}
        tip={t('CUTSCENE_Menu_Look_Through_TT')}
        pressed={settings.values.CutsceneEditor_Look_Through_Camera ?? true}
        onclick={() => toggle('CutsceneEditor_Look_Through_Camera')}
      />
      {#if camera}<span class="text muted">{camera}</span>{/if}
    </Toolbar>
    <div class="timeline">
      <Timeline
        {target}
        label={t('CUTSCENE_Window_Timeline')}
        rows={tree}
        {bars}
        {pins}
        extent={{ start: 0, end: graph.frames }}
        {seekable}
        playhead={clock.at}
        playing={clock.playing}
        viewKey={String(cut)}
        tickLabel={(at) => `${Math.round(seconds(at))}s`}
        tickSteps={[1, 2, 5, 10, 30, 60].map((seconds) => seconds * Math.max(Math.round(framerate), 1))}
        gutter={17}
        snapSeek={false}
        single
        {limit}
        onpick={(pick) => api.call('cutscene/timeline/pick', { ...ofView(), pick })}
        oncommit={(drag, { cut }) =>
          cut === null ? undefined : api.call('cutscene/timeline/drag', { ...ofView(), cut, drag })}
        --timeline-playhead="var(--ImGui_Input_CheckMark)"
        onseek={clock.seek}
        onpin={(_, frames) => {
          const now = panel?.cut
          if (shown && now && frames !== now.frames) resizing = { cutscene: shown.doc, cut: now, frames }
        }}
        onfold={(row, open) => {
          const id = graph.timelines[tree[row]!.at]!.id
          closed = open ? closed.filter((other) => other !== id) : [...closed, id]
        }}
        actions={{ play: clock.toggle, step: clock.step }}
        {oncontext}
        {menu}
        tip={(hit) => tip(hit, graph)}
        readout={(drag) => {
          if (drag.kind === 'pin')
            return t('CUTSCENE_Length_Drag_Frames', drag.at, seconds(drag.at - 1).toFixed(2), graph.frames)
          if (drag.kind === 'move') return readout(drag.id, { start: drag.by, end: drag.by })
          return drag.kind === 'end' ? readout(drag.id, { start: 0, end: drag.by }) : undefined
        }}
      />
    </div>
  </div>
  {#if adding}
    {const { anchor, frame, under } = $derived(adding)}
    <AddEvent
      {api}
      {anchor}
      about={under ? t('CUTSCENE_Timeline_Add_Under', under.place, frame) : t('CUTSCENE_Timeline_Add_Root', frame)}
      onadd={(kind) => run(api.call('cutscene/events/add', { ...ofView(), kind, frame, under: under?.id ?? null }))}
      onclose={() => (adding = undefined)}
    />
  {/if}
  {#if resizing}
    <LengthDialog {api} view={view.view} {...resizing} onclose={() => (resizing = undefined)} />
  {/if}
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .panel :global(.toolbar) {
    flex-wrap: wrap;
  }

  .frames {
    flex: 1 1 8rem;
    max-width: 24rem;
    accent-color: var(--kit-accent);
  }

  .speed :global(.number) {
    width: 5rem;
  }

  .text {
    align-self: center;
    margin: 0 0.3rem;
    white-space: nowrap;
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
