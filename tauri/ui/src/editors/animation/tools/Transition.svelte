<!-- How the clip looks after the end of another one, as the game goes from one to the next (`AnimationTransitionTool.cs`). The
     timeline plays it. Nothing is changed. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource } from '$lib/api'
  import { Button, Combo, Section, t, tooltip } from '$lib/kit'
  import { run, short, useAnimations } from '../ui/shared.svelte'
  import Field from './Field.svelte'
  import Page from './Page.svelte'

  const animations = useAnimations()
  const { api, shared } = animations
  const form = shared.tools.transition
  const clip = $derived(animations.selected)
  const transition = resource(() => animations.transition(), { outdated: animations.outdated })
  const now = $derived(form.before ? (transition.value ?? undefined) : undefined)
  const jump = $derived(now?.jump ?? undefined)
  const problem = $derived(form.before && (transition.error?.message ?? now?.problem))
  const preview = $derived(shared.clock.preview)

  const others = async () => {
    const { clips } = await api.call('animation/clips')
    return clips.filter(({ id }) => id !== clip?.id).map(({ id, name }) => ({ value: String(id), label: name }))
  }
  async function pick(value: string) {
    const { clips } = await api.call('animation/clips')
    const found = clips.find(({ id }) => String(id) === value)
    form.before = found && { id: found.id, name: found.name }
  }
  const setFrames = (frames: number) => {
    form.frames = frames
    form.blend = Math.min(form.blend, frames - 1)
  }

  // One of another character isn't there
  const known = resource(() => api.call('animation/clips'), { outdated: animations.outdated })
  $effect(() => {
    const { before } = form
    if (!before || !known.value || known.value.clips.some(({ id }) => id === before.id)) return
    untrack(() => ([form.before, form.isOn] = [undefined, false]))
  })
</script>

<Page {animations} clip>
  <Section title={t('ANIM_Transition_Header', clip?.name ?? '')} tip={t('ANIM_Transition_Header_TT')}>
    <div class="named" {@attach tooltip(t('ANIM_Transition_Lead_TT'))}>
      <span>{t('ANIM_Transition_Lead')}</span>
      <Combo
        value={form.before ? String(form.before.id) : ''}
        text={form.before?.name ?? ''}
        options={others}
        label={t('ANIM_Transition_Lead')}
        placeholder={t('ANIM_Transition_Pick')}
        onselect={(value) => run(pick(value))}
      />
    </div>
    <Field
      label="ANIM_Transition_Lead_Frames"
      tip="ANIM_Transition_Lead_Frames_TT"
      bind:value={() => form.frames, setFrames}
      range={{ min: 2, max: 600, step: 5, perUnit: 1 }}
    />
    <Field
      label="ANIM_Op_Splice_Blend"
      tip="ANIM_Transition_Blend_TT"
      bind:value={form.blend}
      range={{ min: 0, max: Math.min(form.frames - 1, 60), step: 1, perUnit: 1 }}
    />
    {#if problem}<p class="warning">{problem}</p>{/if}
    {#if jump}
      <p class="muted" {@attach tooltip({ text: t('ANIM_Transition_Jump_TT'), wide: true })}>
        {t('ANIM_Transition_Jump', short(jump.turn, 1), jump.turned ?? '-', short(jump.move, 3), jump.moved ?? '-')}
      </p>
    {/if}
    <div class="wide">
      <Button
        tip={t('ANIM_Transition_Play_TT')}
        disabled={!form.isOn && (!now || !!problem)}
        onclick={() => (form.isOn = !form.isOn)}
      >
        {form.isOn ? t('ANIM_Transition_Stop') : t('ANIM_Transition_Play', form.before?.name ?? '-')}
      </Button>
    </div>
    {#if form.isOn && preview?.blend}
      <p class="muted">
        {t('ANIM_Transition_Playing', preview.lead - 1, preview.lead, preview.lead + preview.blend - 1)}
      </p>
    {/if}
  </Section>
</Page>
