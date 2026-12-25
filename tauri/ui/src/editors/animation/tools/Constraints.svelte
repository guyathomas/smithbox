<!-- Ties the selected bone to another one, or lets it point somewhere (`AnimationConstraintsTool.cs`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource } from '$lib/api'
  import { Button, Checkbox, Combo, EmptyState, Section, t, tooltip } from '$lib/kit'
  import type { AnimationConstraint, AnimationConstraints } from '../../../bindings/ed-animation/tools'
  import { run, useAnimations } from '../ui/shared.svelte'
  import Field from './Field.svelte'
  import Frame from './Frame.svelte'
  import Page from './Page.svelte'
  import Vector from './Vector.svelte'

  const animations = useAnimations()
  const { api, shared } = animations
  const form = shared.tools.constraint
  const id = $derived(animations.selected?.id)
  const first = $derived(form.range.first)
  const target = $derived({ bone: form.target ?? null, offset: $state.snapshot(form.offset) })
  const answer = resource<AnimationConstraints | null>(
    () =>
      id === undefined
        ? Promise.resolve(null)
        : api.startTask('animation/constraints', { clip: id, frame: first, target }).done,
    { outdated: animations.keysOutdated },
  )
  const now = $derived(answer.value ?? undefined)
  const last = $derived((now?.frames ?? 1) - 1)
  const shown = $derived(now?.clip === id ? id : undefined)
  $effect(() => {
    const [clip, end, picked] = [shown, last, shared.range]
    if (clip !== undefined) untrack(() => form.show(clip, end, picked))
  })
  const frame = $derived(Math.min(shared.frame, last))

  const name = $derived(now ? now.bones[now.bone]! : '')
  const nameOf = (bone: number | undefined) => (bone === undefined ? undefined : now?.bones[bone])
  const others = $derived(
    now?.bones
      .map((label, bone) => ({ value: String(bone), label }))
      .filter(({ value }) => value !== String(now.bone)) ?? [],
  )
  const isRange = $derived(form.range.last >= form.range.first)
  const follow = $derived(form.follow !== now?.bone ? nameOf(form.follow) : undefined)
  const point = $derived(t('ANIM_Constraints_Point'))
  const canAim = $derived(form.target === undefined ? form.offset.some((part) => part !== 0) : !!nameOf(form.target))

  function add(constraint: AnimationConstraint) {
    if (!now) return
    const { clip, bone } = now
    run(
      api.call('animation/constraints/add', {
        ...{ clip, bone, blend: form.blend, constraint },
        ...$state.snapshot(form.range),
      }),
    )
  }
</script>

<Page {animations} clip>
  {#if answer.error}
    <p class="warning">{answer.error.message}</p>
  {:else if answer.value === null}
    <EmptyState title={t('ANIM_Constraints_No_Bone')} />
  {:else if now}
    <Section title={name} tip={t('ANIM_Constraints_Header_TT')}>
      <p class="muted">
        {now.limb ? t('ANIM_Constraints_Limb', ...now.limb) : t('ANIM_Constraints_Not_Limb')}
      </p>
    </Section>

    <Section title={t('ANIM_Constraints_Range')} tip={t('ANIM_Constraints_Range_TT')}>
      <Frame
        label="ANIM_Ik_Plant_From"
        tip="ANIM_Constraints_Range_TT"
        bind:value={form.range.first}
        {last}
        now={frame}
      />
      <Frame label="ANIM_Ik_Plant_To" tip="ANIM_Constraints_Range_TT" bind:value={form.range.last} {last} now={frame} />
      <Field
        label="ANIM_Ik_Plant_Blend"
        tip="ANIM_Constraints_Blend_TT"
        bind:value={form.blend}
        range={{ min: 0, max: 30, step: 1, perUnit: 1 }}
      />
    </Section>

    <Section title={t('ANIM_Constraints_Child_Of')} tip={t('ANIM_Constraints_Child_Of_TT')}>
      <div class="named" {@attach tooltip(t('ANIM_Constraints_Follow_TT'))}>
        <span>{t('ANIM_Constraints_Follow')}</span>
        <Combo
          value={follow === undefined ? '' : String(form.follow)}
          options={others}
          label={t('ANIM_Constraints_Follow')}
          placeholder={t('ANIM_Constraints_Pick_Bone')}
          onselect={(bone) => void (form.follow = Number(bone))}
        />
      </div>
      <Frame
        label="ANIM_Constraints_Reference"
        tip="ANIM_Constraints_Reference_TT"
        bind:value={form.reference}
        {last}
        now={frame}
      />
      <Checkbox
        checked={form.keepRotation}
        tip={t('ANIM_Constraints_Keep_Rotation_TT')}
        onchange={(on) => void (form.keepRotation = on)}
      >
        {t('ANIM_Constraints_Keep_Rotation')}
      </Checkbox>
      <div class="wide">
        <Button
          tip={t('ANIM_Constraints_Child_Of_TT')}
          disabled={!isRange || follow === undefined}
          onclick={() =>
            form.follow !== undefined &&
            add({
              kind: 'ChildOf',
              bone: form.follow,
              reference: form.reference,
              keepRotation: form.keepRotation,
            })}
        >
          {t('ANIM_Constraints_Child_Of_Button', name, follow ?? '-', form.range.first, form.range.last)}
        </Button>
      </div>
    </Section>

    <Section title={t('ANIM_Constraints_Aim')} tip={t('ANIM_Constraints_Aim_TT')}>
      <div class="named" {@attach tooltip(t('ANIM_Constraints_Target_TT'))}>
        <span>{t('ANIM_Constraints_Target')}</span>
        <Combo
          value={nameOf(form.target) === undefined ? '' : String(form.target)}
          options={[{ value: '', label: point }, ...others]}
          label={t('ANIM_Constraints_Target')}
          onselect={(bone) => void (form.target = bone === '' ? undefined : Number(bone))}
        />
      </div>
      <Vector
        label="ANIM_Constraints_Offset"
        tip="ANIM_Constraints_Offset_TT"
        value={form.offset}
        digits={3}
        target=""
        onchange={(axis, value) => (form.offset[axis] = value)}
      />
      <p class="muted">{t('ANIM_Constraints_Aim_Axis', now.axis)}</p>
      <div class="wide">
        <Button
          tip={t('ANIM_Constraints_Aim_TT')}
          disabled={!isRange || !canAim}
          onclick={() => add({ kind: 'Aim', target })}
        >
          {t('ANIM_Constraints_Aim_Button', name, nameOf(form.target) ?? point, form.range.first, form.range.last)}
        </Button>
      </div>
    </Section>
  {/if}
</Page>
