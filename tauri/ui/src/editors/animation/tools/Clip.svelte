<!-- What the selected clip is, and the operations on all of it or a range (`AnimationClipView.cs`). Fields only do something with
     their button. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource } from '$lib/api'
  import { Button, Checkbox, Combo, EmptyState, ErrorPanel, Progress, Section, t, TextField, tooltip } from '$lib/kit'
  import { navigate, report } from '$lib/shell'
  import type { AnimationClipDetails } from '../../../bindings/ed-animation/page'
  import { run, short, useAnimations } from '../ui/shared.svelte'
  import Field from './Field.svelte'

  const animations = useAnimations()
  const { api, shared, state: answer, clips, operate } = animations
  const form = shared.clip
  const open = $derived(animations.open)
  const clip = $derived(animations.selected)
  const id = $derived(clip?.id)
  const doc = $derived(open?.doc)

  const outdated = {
    outdated: (event: Parameters<typeof animations.outdated>[0]) =>
      event.kind === 'doc-changed' && event.project === api.id && doc !== undefined && event.docs.includes(doc),
  }
  const details = resource<AnimationClipDetails | undefined>(
    () => (id === undefined ? Promise.resolve(undefined) : api.startTask('animation/clip/details', { clip: id }).done),
    outdated,
  )
  const now = $derived(details.value)
  const last = $derived((now?.frames ?? 2) - 1)
  $effect(() => {
    if (clip && now) untrack(() => form.show(clip, now, shared.range))
  })
  // The timeline sets the range
  let seen = shared.range
  $effect(() => {
    const range = shared.range
    untrack(() => {
      if (range !== seen && range && range.last <= last) form.setRange(range)
      seen = range
    })
  })

  const offer = resource(
    () => (id === undefined ? Promise.resolve(null) : api.call('animation/clip/retime', { clip: id })),
    { outdated: animations.outdated },
  )
  const links = resource(
    () => (id === undefined ? Promise.resolve(null) : api.call('animation/clip/links', { clip: id })),
    { outdated: animations.outdated },
  )

  const busy = $derived(form.job.running)
  const whole = $derived({ min: 0, max: last, step: 1, perUnit: 1 })
  const count = (min: number, max: number) => ({ min, max, step: 1, perUnit: 1 })

  // Trim
  const canTrim = $derived(form.trim.last - form.trim.first >= 1 && form.trim.last - form.trim.first < last)

  // The speed and the number of frames follow each other
  const speed = $derived(last / Math.max(form.frames - 1, 1))
  const setSpeed = (speed: number) => void (form.frames = Math.max(Math.round(last / speed) + 1, 2))
  /** A bone that turns more than half a turn between two frames goes the other way round. */
  const tooFast = (speed: number) =>
    now && now.largestStep * speed > 180
      ? t('ANIM_Op_Speed_Warning', now.largestStep.toFixed(0), (now.largestStep * speed).toFixed(0))
      : undefined

  // Another clip behind it
  const other = $derived(form.with)
  const problem = resource<string | null>(
    () =>
      id === undefined || !other
        ? Promise.resolve(null)
        : api.startTask('animation/clip/append-problem', { clip: id, with: other.id }).done,
    outdated,
  )
  const others = async () => {
    const { clips } = await api.call('animation/clips')
    return clips.filter((other) => other.id !== id).map(({ id, name }) => ({ value: String(id), label: name }))
  }
  async function pick(value: string) {
    const { clips } = await api.call('animation/clips')
    const found = clips.find(({ id }) => String(id) === value)
    form.with = found && { id: found.id, name: found.name }
  }

  // A range
  const span = $derived(form.range.last - form.range.first)
  const rangeSpeed = $derived(span / form.length)
  const canRemove = $derived(form.range.first >= 1 && form.range.last <= last - 1 && span >= 0)
  async function retimeRange() {
    const [range, length] = [$state.snapshot(form.range), form.length]
    if (!(await operate({ kind: 'RetimeRange', ...range, length }))) return
    // It is what the timeline shows now, too
    shared.range = { first: range.first, last: range.first + length }
  }
  async function removeFrames() {
    if (await operate({ kind: 'RemoveFrames', ...$state.snapshot(form.range) })) shared.range = undefined
  }
  const at = $derived(Math.min(shared.frame, last))

  // Smoothing
  const selected = resource(() => api.call('animation/bones/selected'), { outdated: animations.keysOutdated })
  const bones = $derived(form.selectedOnly ? (selected.value ?? []).filter((bone) => bone >= 0) : null)
  const root = $derived(form.root && !!now?.rootFrames)
  const hasNothing = $derived(bones?.length === 0 && !root)

  async function retimeEvents(link: string) {
    if (id === undefined) return
    const clip = id
    await navigate(link, api.id)
    await api.call('animation/clip/retime/dismiss', { clip })
    form.retimeSent = clip
  }
  // A later step has events of its own to send
  $effect(() => {
    if (offer.value) form.retimeSent = undefined
  })
  async function makeEntry(link: string) {
    const clip = id
    await navigate(link, api.id)
    form.entrySent = clip
  }

  async function create() {
    if (id === undefined) return
    const [clip, name] = [id, form.name]
    form.nameProblem = undefined
    try {
      const problem = await api.call('animation/clip/name-problem', { name })
      if (problem) form.nameProblem = problem
      else await api.startTask('animation/clip/duplicate', { clip, name }).done
    } catch (error) {
      report(error)
    }
  }
</script>

{#snippet wide(text: string, tip: string, enabled: boolean, act: () => unknown)}
  <div class="wide">
    <Button {tip} disabled={!enabled || busy} onclick={() => void act()}>{text}</Button>
  </div>
{/snippet}

{#if answer.error && !answer.value}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if answer.value && !open}
  <EmptyState title={t('ANIM_Clips_No_Character')} />
{:else if clips.value && !clip}
  <EmptyState title={t('ANIM_Clip_None')} />
{:else if clip && details.error}
  <EmptyState title={t('ANIM_Clip_Unreadable', clip.name)} />
{:else if clip && now && open}
  <div class="page">
    <Section title={clip.name} tip={t('ANIM_Clip_Header_TT')}>
      <div class="info">
        <p class="muted">{clip.state}</p>
        <p>
          {t(
            'ANIM_Clip_Info_Frames',
            now.frames,
            now.duration.toFixed(2),
            now.frameDuration > 0 ? (1 / now.frameDuration).toFixed(0) : 0,
          )}
        </p>
        <p>{t('ANIM_Clip_Info_Tracks', now.tracks, open.bones)}</p>
        <p>{t(now.rootMotion ? 'ANIM_Clip_Info_Root_Motion' : 'ANIM_Clip_Info_No_Root_Motion')}</p>
        {#if now.additive}<p>{t('ANIM_Clip_Info_Additive')}</p>{/if}
        {#if now.keys}<p>{t('ANIM_Clip_Info_Offsets', now.keys, now.keyBones)}</p>{/if}
        {#if now.layers > 1}<p>{t('ANIM_Clip_Info_Layers', now.layers, now.activeLayer)}</p>{/if}
        <p class="muted">{clip.binder}</p>
      </div>
    </Section>
    {#if form.job.running}
      <Progress value={form.job.info?.progress ?? null} label={form.job.info?.message ?? ''} />
    {/if}

    {#if form.retimeSent === clip.id}
      <p>{t('ANIM_Retime_Events_Sent')}</p>
    {:else if offer.value}
      {const { text, tip, link, refusal } = $derived(offer.value)}
      <div class="offer" role="group" aria-label={t('ANIM_Retime_Events_Apply')}>
        <p class="warning" {@attach tooltip(tip ? { text: tip, wide: true } : undefined)}>{text}</p>
        <div class="line">
          <Button
            tip={refusal ?? t('ANIM_Retime_Events_Apply_TT')}
            disabled={!!refusal}
            onclick={() => run(retimeEvents(link))}
          >
            {t('ANIM_Retime_Events_Apply')}
          </Button>
          <Button
            tip={t('ANIM_Retime_Events_Dismiss_TT')}
            onclick={() => run(api.call('animation/clip/retime/dismiss', { clip: clip.id }))}
          >
            {t('ANIM_Retime_Events_Dismiss')}
          </Button>
        </div>
        {#if refusal}<p class="muted">{refusal}</p>{/if}
      </div>
    {/if}

    <Section title={t('ANIM_Op_Trim')} tip={t('ANIM_Op_Trim_TT')}>
      <Field label="ANIM_Op_Trim_First" tip="ANIM_Op_Trim_TT" bind:value={form.trim.first} range={whole} />
      <Field label="ANIM_Op_Trim_Last" tip="ANIM_Op_Trim_TT" bind:value={form.trim.last} range={whole} />
      {@render wide(t('ANIM_Op_Trim_Button', form.trim.first, form.trim.last), t('ANIM_Op_Trim_TT'), canTrim, () =>
        operate({ kind: 'Trim', ...$state.snapshot(form.trim) }),
      )}
    </Section>

    <Section title={t('ANIM_Op_Retime_Header')} tip={t('ANIM_Op_Retime_Header_TT')}>
      <Field
        label="ANIM_Op_Speed"
        tip="ANIM_Op_Speed_TT"
        bind:value={() => Number(speed.toFixed(2)), setSpeed}
        range={{ min: 0.05, max: 20, step: 0.1, perUnit: 100 }}
      />
      <Field label="ANIM_Op_Frames" tip="ANIM_Op_Frames_TT" bind:value={form.frames} range={count(2, 100_000)} />
      {#if tooFast(speed)}<p class="warning">{tooFast(speed)}</p>{/if}
      {@render wide(
        t('ANIM_Op_Retime_Button', form.frames, short(speed, 2)),
        t('ANIM_Op_Retime_TT'),
        form.frames !== now.frames,
        () => operate({ kind: 'Retime', frames: form.frames }),
      )}
    </Section>

    <Section title={t('ANIM_Op_Direction_Header')} tip={t('ANIM_Op_Direction_Header_TT')}>
      {@render wide(t('ANIM_Op_Reverse'), t('ANIM_Op_Reverse_TT'), true, () => operate({ kind: 'Reverse' }))}
      {@render wide(
        t('ANIM_Op_Mirror'),
        t(now.additive ? 'ANIM_Op_Mirror_Additive' : 'ANIM_Op_Mirror_TT'),
        !now.additive,
        () => operate({ kind: 'Mirror' }),
      )}
      {#if now.unpaired.length}
        <p class="warning" {@attach tooltip({ text: now.unpaired.join('\n'), wide: true })}>
          {t('ANIM_Op_Mirror_Unpaired', now.unpaired.length)}
        </p>
      {/if}
    </Section>

    <Section title={t('ANIM_Op_Splice')} tip={t('ANIM_Op_Splice_TT')}>
      <div class="field">
        <span>{t('ANIM_Op_Splice_Clip')}</span>
        <Combo
          value={other ? String(other.id) : ''}
          text={other?.name ?? ''}
          options={others}
          label={t('ANIM_Op_Splice_Clip')}
          placeholder={t('ANIM_Op_Splice_Pick')}
          onselect={(value) => run(pick(value))}
        />
      </div>
      <Field
        label="ANIM_Op_Splice_Blend"
        tip="ANIM_Op_Splice_Blend_TT"
        bind:value={form.blend}
        range={count(0, 1000)}
      />
      {#if other && problem.value}<p class="warning">{problem.value}</p>{/if}
      {#if other && problem.error}<p class="warning">{problem.error.message}</p>{/if}
      {@render wide(
        other ? t('ANIM_Op_Splice_Button', other.name) : t('ANIM_Op_Splice_Button_None'),
        t('ANIM_Op_Splice_TT'),
        !!other && problem.value === null && !problem.error,
        () => other && operate({ kind: 'Append', with: other.id, blend: form.blend }),
      )}
    </Section>

    <Section title={t('ANIM_Range_Header')} tip={t('ANIM_Range_Header_TT')}>
      <Field label="ANIM_Op_Trim_First" tip="ANIM_Range_Frames_TT" bind:value={form.range.first} range={whole} />
      <Field label="ANIM_Op_Trim_Last" tip="ANIM_Range_Frames_TT" bind:value={form.range.last} range={whole} />
      <Field label="ANIM_Range_Length" tip="ANIM_Range_Retime_TT" bind:value={form.length} range={count(1, 100_000)} />
      {#if span >= 1}
        <p class="muted">{t('ANIM_Range_Speed', span, short(rangeSpeed, 2))}</p>
        {#if tooFast(rangeSpeed)}<p class="warning">{tooFast(rangeSpeed)}</p>{/if}
      {/if}
      {@render wide(
        t('ANIM_Range_Retime_Button', form.range.first, form.range.last, form.length),
        t('ANIM_Range_Retime_TT'),
        span >= 1 && form.length !== span,
        retimeRange,
      )}
      {@render wide(
        t('ANIM_Range_Remove', form.range.first, form.range.last),
        t(canRemove ? 'ANIM_Range_Remove_TT' : 'ANIM_Range_Remove_Ends_TT'),
        canRemove,
        removeFrames,
      )}
      <Field label="ANIM_Range_Hold_Count" tip="ANIM_Range_Hold_TT" bind:value={form.hold} range={count(1, 10_000)} />
      {@render wide(t('ANIM_Range_Hold_Button', at, form.hold), t('ANIM_Range_Hold_TT'), true, () =>
        operate({ kind: 'HoldFrame', at, count: form.hold }),
      )}
    </Section>

    <Section title={t('ANIM_Smooth_Header')} tip={t('ANIM_Smooth_Header_TT')}>
      <Field label="ANIM_Smooth_Radius" tip="ANIM_Smooth_Radius_TT" bind:value={form.radius} range={count(1, 15)} />
      <Checkbox
        checked={form.selectedOnly}
        tip={t('ANIM_Smooth_Selected_TT')}
        onchange={(on) => void (form.selectedOnly = on)}
      >
        {t('ANIM_Smooth_Selected')}
      </Checkbox>
      <Checkbox
        checked={form.root}
        tip={t('ANIM_Smooth_Root_TT')}
        disabled={!now.rootFrames}
        onchange={(on) => void (form.root = on)}
      >
        {t('ANIM_Smooth_Root')}
      </Checkbox>
      {@render wide(
        t('ANIM_Smooth_Apply', form.range.first, form.range.last),
        t(hasNothing ? 'ANIM_Smooth_Nothing_TT' : 'ANIM_Smooth_Apply_TT'),
        !hasNothing && span >= 0,
        () =>
          operate({
            kind: 'Smooth',
            ...$state.snapshot(form.range),
            radius: form.radius,
            root,
            bones: $state.snapshot(bones),
          }),
      )}
    </Section>

    <Section title={t('ANIM_New_Id_Header')} tip={t('ANIM_New_Id_Header_TT')}>
      <div class="field" {@attach tooltip({ text: t('ANIM_New_Id_Create_TT'), wide: true })}>
        <span>{t('ANIM_New_Id_Name')}</span>
        <TextField
          value={form.name}
          label={t('ANIM_New_Id_Name')}
          error={form.nameProblem}
          oncommit={(text) => {
            ;[form.name, form.nameProblem] = [text, undefined]
          }}
        />
      </div>
      {@render wide(t('ANIM_New_Id_Create_Button', form.name), t('ANIM_New_Id_Create_TT'), !!form.name.trim(), create)}
    </Section>

    <Section title={t('ANIM_Links_Header')} tip={t('ANIM_Links_Header_TT')}>
      {#if links.value}
        {const to = $derived(links.value)}
        {@render wide(
          t('ANIM_Register_Behavior'),
          to.registerRefusal ?? t('ANIM_Register_Behavior_TT'),
          !to.registerRefusal,
          () => run(navigate(to.register, api.id)),
        )}
        {@render wide(
          t('ANIM_Open_Time_Act'),
          t(to.timeAct ? 'ANIM_Open_Time_Act_TT' : 'ANIM_Open_Time_Act_No_Entry'),
          !!to.timeAct,
          () => to.timeAct && run(navigate(to.timeAct, api.id)),
        )}
        {#if to.knowsTimeActs && !to.timeAct}
          {#if !to.makeEntry}
            <p class="muted">{t('ANIM_New_Id_Time_Act_Note')}</p>
          {:else if form.entrySent === clip.id}
            <p class="muted">{t('ANIM_Time_Act_Entry_Sent')}</p>
          {:else}
            {const { link, template, templateHasEntry } = $derived(to.makeEntry)}
            {@render wide(
              t('ANIM_Time_Act_Entry_Make'),
              t(templateHasEntry ? 'ANIM_Time_Act_Entry_Make_TT' : 'ANIM_Time_Act_Entry_No_Template', template),
              templateHasEntry,
              () => run(makeEntry(link)),
            )}
          {/if}
        {/if}
      {/if}
    </Section>

    <Section title={t('ANIM_Revert_Header')} tip={t('ANIM_Op_Revert_TT')}>
      {@render wide(t('ANIM_Op_Revert'), t('ANIM_Op_Revert_TT'), clip.edited && !clip.isNew, () =>
        run(api.call('animation/clip/revert', { clip: clip.id })),
      )}
    </Section>
  </div>
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.5rem;
  }

  .info p,
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .field {
    display: grid;
    grid-template-columns: 7rem minmax(0, 1fr);
    align-items: baseline;
  }

  .offer,
  .wide {
    display: flex;
    flex-direction: column;
  }

  .offer {
    gap: 0.3rem;
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  .muted {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
