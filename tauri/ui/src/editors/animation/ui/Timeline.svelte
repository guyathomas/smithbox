<!-- The selected clip over time: its keys, the events of its time act, and the curves of a bone; and the clock that plays it
     (`AnimationTimelineView.cs`). -->
<script lang="ts">
  import { untrack } from 'svelte'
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
    type MenuItem,
  } from '$lib/kit'
  import { defineShortcuts, Job } from '$lib/shell'
  import { clampGroup, roundEven, Timeline, type Before, type Drag, type Dragged, type Hit } from '$lib/timeline'
  import type { AnimationTimeline } from '../../../bindings/ed-animation/keying'
  import { item } from '../../hkx/ui/menus'
  import Curves from './Curves.svelte'
  import { ROOT_MOTION, useKeys } from './keys.svelte'
  import { onOff } from './menus'
  import { useClock } from './player.svelte'
  import { run, short, useAnimations, useSettings } from './shared.svelte'

  const animations = useAnimations()
  const { api, shared, state: answer, clips } = animations
  const clock = shared.clock
  useClock(clock)
  const settings = useSettings()
  const clip = $derived(animations.selected)
  const id = $derived(clip?.id)
  const keys = useKeys({ api, selected: () => id })

  const boneRows = $derived(settings.values.Interface_AnimationEditor_Timeline_Bone_Rows ?? true)
  const events = $derived(settings.values.Interface_AnimationEditor_Timeline_Events ?? true)
  const curves = $derived(settings.values.Interface_AnimationEditor_Timeline_Curves ?? false)
  const asked = resource<AnimationTimeline | undefined>(
    () =>
      id === undefined
        ? Promise.resolve(undefined)
        : api.startTask('animation/timeline', { clip: id, boneRows, events }).done,
    { outdated: animations.keysOutdated },
  )
  const graph = $derived(asked.value?.clip === id ? asked.value : undefined)
  const last = $derived(Math.max((graph?.frames ?? 1) - 1, 0))
  const everything = $derived({ start: 0, end: Math.max(last, 1) })
  const seekable = $derived({ start: 0, end: last })
  const target = $derived(graph?.clip)
  const selection = $derived(graph?.selection)

  let of = untrack(() => id)
  $effect(() => {
    const now = id
    untrack(() => {
      if (now !== of) shared.range = undefined
      of = now
    })
  })
  $effect(() => {
    if (!graph) return
    const { clip, frames, frameDuration } = graph
    untrack(() => {
      clock.show(clip, frames, frameDuration)
      if (shared.range && shared.range.last >= frames) shared.range = undefined
    })
  })

  // Keys

  let timeline = $state<ReturnType<typeof Timeline>>()
  const before = $derived(graph?.keyFrames.findLast((frame) => frame < clock.frame))
  const after = $derived(graph?.keyFrames.find((frame) => frame > clock.frame))
  const nameOf = $derived(new Map(graph?.marks.map(({ id }, at) => [id, graph.markNames[at]!])))
  const tipOf = $derived(new Map(graph?.bars.map(({ id }, at) => [id, graph.barTips[at]!])))

  const removeKeys = () => (selection?.count ? void run(keys.edit({ kind: 'DeleteSelected' })) : false)
  const copyKeys = () => (selection?.count ? keys.copy() : false)
  const pasteKeys = () => (graph?.canPaste ? void run(keys.edit({ kind: 'Paste', frame: clock.frame })) : false)
  const selectAll = () => {
    if (id !== undefined) run(api.call('animation/timeline/select-all', { clip: id }))
  }
  const context = 'animation/timeline'
  defineShortcuts([
    { id: 'Delete', context, run: removeKeys },
    { id: 'Copy', context, run: copyKeys },
    { id: 'Paste', context, run: pasteKeys },
    { id: 'SelectAll', context, run: selectAll },
  ])

  /** Rust keeps the group inside of the clip in the same way. */
  const limit = (drag: Drag, { selected }: Before): Drag =>
    drag.kind === 'move' ? { ...drag, by: clampGroup(drag.by, selected, seekable) } : drag

  function selectRow(row: number, add: boolean) {
    const bone = graph?.bones[row]
    if (bone != null) run(api.call('animation/bones/select', { bone, add: add && bone !== ROOT_MOTION }))
  }

  function menu(hit: Hit): MenuItem[] {
    if (hit.on !== 'mark' || !selection) return []
    if (hit.selected) return keys.menu(selection)
    // It is selected by the time that something is chosen
    return keys.menu({ ...selection, ease: null }, nameOf.get(hit.mark.id))
  }

  function tip(hit: Hit): string | undefined {
    if (hit.on === 'mark') return t('ANIM_Timeline_Hover_Key', nameOf.get(hit.mark.id) ?? '', hit.mark.at)
    if (hit.on === 'bar') return tipOf.get(hit.bar.id)
    if (hit.on === 'ruler') return t('ANIM_Timeline_Hover_Frame', Math.min(Math.max(roundEven(hit.at), 0), last))
    if (hit.on === 'label' && graph?.bones[hit.row] != null) return t('ANIM_Timeline_Hover_Row_Name')
    return undefined
  }

  function readout(drag: Dragged): string | undefined {
    if (drag.kind === 'move') return `${drag.by > 0 ? '+' : ''}${drag.by}`
    if (drag.kind === 'scale') return `× ${short(drag.factor, 2)}`
    if (drag.kind !== 'range') return undefined
    const { start, end } = drag.range
    return t('ANIM_Timeline_Range', start, end, end - start)
  }

  // Options

  const reload = new Job<unknown>()
  const speedName = $derived(t('ANIM_Playback_Speed').split(':')[0]!)
  const cog = (): MenuItem[] => [
    {
      label: t('ANIM_Timeline_Playback_Menu'),
      items: [
        {
          label: t('ANIM_Playback_Loop'),
          tip: t('ANIM_Timeline_Loop_TT'),
          checked: clock.loop,
          onselect: () => void (clock.loop = !clock.loop),
        },
        item('ANIM_Timeline_Reset_Speed', () => (clock.speed = 1), {
          tip: t('ANIM_Timeline_Reset_Speed_TT'),
          disabled: clock.speed === 1,
        }),
      ],
    },
    {
      label: t('ANIM_Timeline_Display_Menu'),
      items: [
        onOff(settings, 'Interface_AnimationEditor_Timeline_Events', 'ANIM_Timeline_Show_Events'),
        onOff(settings, 'Interface_AnimationEditor_Timeline_Bone_Rows', 'ANIM_Timeline_Bone_Rows'),
        onOff(settings, 'Interface_AnimationEditor_Timeline_Curves', 'ANIM_Timeline_Curves'),
      ],
    },
    '-',
    {
      label: t('ANIM_Timeline_Fit'),
      tip: t('ANIM_Timeline_Fit_TT'),
      shortcut: 'Home',
      onselect: () => timeline?.fit(),
    },
  ]
  const toggle = (what: 'Events' | 'Bone_Rows' | 'Curves', now: boolean) =>
    settings.set({ [`Interface_AnimationEditor_Timeline_${what}`]: !now })
</script>

{#snippet button(
  icon: 'FastBackward' | 'Backward' | 'StepBackward' | 'StepForward' | 'Forward' | 'FastForward',
  key: string,
  act: () => void,
  enabled = true,
)}
  <IconButton {icon} label={t(key)} disabled={!enabled} onclick={act} />
{/snippet}

{#if answer.error && !answer.value}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if answer.value && !animations.open}
  <EmptyState title={t('ANIM_Clips_No_Character')} />
{:else if clips.value && !clip}
  <EmptyState title={t('ANIM_Clip_None')} />
{:else if asked.error && !graph}
  <EmptyState title={asked.error.message} />
{:else if graph && selection}
  <div class="panel">
    <Toolbar label={t('ANIM_Window_Timeline')}>
      <Menu icon="Cogs" label={t('EDITOR_CogMenu_TT')} items={cog} />
      {@render button('FastBackward', 'ANIM_Timeline_First', () => clock.seek(0))}
      {@render button(
        'Backward',
        'ANIM_Timeline_Previous_Key',
        () => before !== undefined && clock.seek(before),
        before !== undefined,
      )}
      {@render button('StepBackward', 'ANIM_Timeline_Step_Back', () => clock.step(-1))}
      <IconButton
        icon={clock.playing ? 'Pause' : 'Play'}
        label={t(clock.playing ? 'ANIM_Playback_Pause' : 'ANIM_Playback_Play')}
        tip={t('ANIM_Timeline_Play_TT')}
        onclick={clock.toggle}
      />
      {@render button('StepForward', 'ANIM_Timeline_Step_Forward', () => clock.step(1))}
      {@render button(
        'Forward',
        'ANIM_Timeline_Next_Key',
        () => after !== undefined && clock.seek(after),
        after !== undefined,
      )}
      {@render button('FastForward', 'ANIM_Timeline_Last', () => clock.seek(last))}
      <IconButton
        icon="Repeat"
        label={t('ANIM_Playback_Loop')}
        tip={t('ANIM_Timeline_Loop_TT')}
        pressed={clock.loop}
        onclick={() => (clock.loop = !clock.loop)}
      />
      <div class="speed" {@attach tooltip({ text: t('ANIM_Timeline_Speed_TT'), wide: true })}>
        <RangeField
          value={clock.speed}
          range={{ min: 0.05, max: 2, step: 0.01, perUnit: 100 }}
          label={speedName}
          onchange={(speed) => (clock.speed = speed)}
          live
          bare
        />
      </div>
      <IconButton
        icon="Bolt"
        label={t('ANIM_Timeline_Show_Events')}
        tip={t('ANIM_Timeline_Show_Events_TT')}
        pressed={events}
        onclick={() => toggle('Events', events)}
      />
      <IconButton
        icon="ListUl"
        label={t('ANIM_Timeline_Bone_Rows')}
        tip={t('ANIM_Timeline_Bone_Rows_TT')}
        pressed={boneRows}
        onclick={() => toggle('Bone_Rows', boneRows)}
      />
      <IconButton
        icon="LineChart"
        label={t('ANIM_Timeline_Curves')}
        tip={t('ANIM_Timeline_Curves_TT')}
        pressed={curves}
        onclick={() => toggle('Curves', curves)}
      />
      <span class="text">
        {t(
          'ANIM_Timeline_Position',
          clock.frame,
          last,
          (clock.at * graph.frameDuration).toFixed(2),
          (last * graph.frameDuration).toFixed(2),
        )}
      </span>
    </Toolbar>
    <div class="timeline">
      <Timeline
        bind:this={timeline}
        {target}
        viewKey={`${graph.clip}/${graph.frames}`}
        label={t('ANIM_Window_Timeline')}
        rows={graph.rows}
        bars={graph.bars}
        marks={graph.marks}
        range={shared.range && { start: shared.range.first, end: shared.range.last }}
        extent={everything}
        {seekable}
        playhead={clock.at}
        playing={clock.playing}
        tickSteps={[1, 2, 5, 10, 15, 30, 60, 120, 300, 600]}
        gutter={9}
        rowHeight={1.3}
        wheel="zoom"
        boxBy="centre"
        gesture={({ shift, alt }) => ({ kind: shift ? 'scale' : undefined, copy: alt })}
        {limit}
        onpick={(pick, clip) =>
          clip === undefined ? undefined : api.call('animation/timeline/pick', { clip, boneRows, pick })}
        onclick={(hit) => {
          // A click on a key goes to it, and one beside the keys to that frame
          if (hit.on === 'mark') clock.seek(hit.mark.at)
          if (hit.on === 'track') clock.seek(roundEven(hit.at))
        }}
        oncommit={(drag, clip) => keys.edit({ kind: 'Drag', drag }, clip)}
        onseek={clock.seek}
        onrange={(range) => (shared.range = range && { first: range.start, last: range.end })}
        onlabel={(row, { ctrl }) => selectRow(row, ctrl)}
        actions={{ play: clock.toggle, step: clock.step, start: () => timeline?.fit() }}
        nudge={({ alt }) => (alt ? graph.marks.find(({ selected }) => selected)?.id : undefined)}
        {menu}
        {tip}
        {readout}
        below={curves ? below : undefined}
        --timeline-playhead="var(--ImGui_Input_CheckMark)"
      />
    </div>
    <footer>
      <Button plain tip={t('ANIM_Timeline_Fit_TT')} onclick={() => timeline?.fit()}>{t('ANIM_Timeline_Fit')}</Button>
      {#if graph.layer !== null}
        <span {@attach tooltip(t('ANIM_Timeline_Layer_TT'))}>{t('ANIM_Timeline_Layer', graph.layer)}</span>
      {/if}
      {#if shared.range}
        {const { first, last } = $derived(shared.range)}
        <span {@attach tooltip(t('ANIM_Timeline_Range_TT'))}>
          {t('ANIM_Timeline_Range', first, last, last - first)}
        </span>
        <Button plain onclick={() => (shared.range = undefined)}>{t('ANIM_Timeline_Range_Clear')}</Button>
      {/if}
      {#if selection.count}
        <span {@attach tooltip({ text: t('ANIM_Timeline_Selection_Hint'), wide: true })}>
          {t('ANIM_Timeline_Selected_Keys', selection.count)}
        </span>
      {/if}
      {#if events}
        <Button
          plain
          tip={t('ANIM_Timeline_Events_Reload_TT')}
          disabled={!!reload.running}
          onclick={() => void reload.run((options) => api.startTask('animation/time-acts/refresh', null, options))}
        >
          {t('ANIM_Timeline_Events_Reload')}
        </Button>
        {#if reload.error}<span class="warning">{reload.error.message}</span>{/if}
        {#if graph.events}<span>{graph.events}</span>{/if}
      {/if}
    </footer>
  </div>
{/if}

{#snippet below(axis: import('$lib/timeline').Axis, left: number)}
  {#if id !== undefined}<Curves {animations} {keys} {settings} clip={id} {axis} {left} />{/if}
{/snippet}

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

  .speed :global(.number) {
    width: 4.5rem;
  }

  .text {
    align-self: center;
    margin: 0 0.3rem;
    white-space: pre;
  }

  .timeline {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }

  footer {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 0.7rem;
    padding: 0.1rem 0.4rem;
    border-top: 1px solid var(--kit-line);
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
