<!-- The same change for all clips that are picked together (`AnimationBatchTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, EmptyState, Progress, Section, t, TextField, tooltip } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { AnimationBatchEdit } from '../../../bindings/ed-animation/tools'
  import { short, useAnimations } from '../ui/shared.svelte'
  import Field from './Field.svelte'
  import Page from './Page.svelte'

  const animations = useAnimations()
  const { api, shared } = animations
  const form = shared.tools.batch
  const doc = $derived(animations.open?.doc)
  const answer = resource(() => (doc === undefined ? Promise.resolve(undefined) : api.call('animation/batch')), {
    outdated: animations.keysOutdated,
  })
  const names = $derived(answer.value?.clips ?? [])
  const count = $derived(names.length)
  const copied = $derived(answer.value?.copied ?? undefined)
  const busy = $derived(!!form.job.running)

  async function edit(edit: AnimationBatchEdit) {
    const error = await form.job.run((options) => api.startTask('animation/batch/edit', edit, options))
    if (error) report(error)
    return !error
  }
  async function scale() {
    const { ground, vertical, turn } = form
    if (await edit({ kind: 'RootMotion', ground, vertical, turn })) [form.ground, form.vertical, form.turn] = [1, 1, 1]
  }
  const isScaled = $derived([form.ground, form.vertical, form.turn].some((factor) => Math.abs(factor - 1) >= 1e-4))
  const factor = { min: 0, max: 20, step: 0.1, perUnit: 100 }
  const pasteTip = $derived(copied ? t('ANIM_Batch_Paste_TT', copied.from, copied.frame) : t('ANIM_Clipboard_Empty'))
  const weightLayer = $derived(form.weightLayer.trim())
</script>

{#snippet wide(text: string, tip: string, enabled: boolean, act: () => unknown)}
  <div class="wide">
    <Button {tip} disabled={!enabled || busy} onclick={() => void act()}>{text}</Button>
  </div>
{/snippet}

{#snippet layer(which: 'layer' | 'weightLayer', label: string, tip: string, hint: string)}
  <div class="named" {@attach tooltip({ text: t(tip), wide: true })}>
    <span>{t(label)}</span>
    <TextField
      value={form[which]}
      label={t(label)}
      placeholder={t(hint)}
      oncommit={(text) => void (form[which] = text)}
    />
  </div>
{/snippet}

<Page {animations}>
  {#if answer.value && !count}
    <EmptyState title={t('ANIM_Batch_Hint')} />
  {:else if count}
    <Section title={t('ANIM_Batch_Header', count)} tip={t('ANIM_Batch_Header_TT')}>
      <p class="muted">{names.slice(0, 6).join(', ')}{count > 6 ? ', ...' : ''}</p>
    </Section>
    {#if form.job.running}
      <Progress
        value={form.job.info?.progress ?? null}
        label={form.job.info?.message ?? ''}
        oncancel={() => form.job.cancel()}
      />
    {/if}

    <Section title={t('ANIM_Op_Speed')} tip={t('ANIM_Batch_Speed_TT')}>
      <Field
        label="ANIM_Op_Speed"
        tip="ANIM_Batch_Speed_TT"
        bind:value={form.speed}
        range={{ min: 0.05, max: 20, step: 0.1, perUnit: 100 }}
      />
      {@render wide(
        t('ANIM_Batch_Speed_Button', short(form.speed, 2), count),
        t('ANIM_Batch_Speed_TT'),
        Math.abs(form.speed - 1) >= 1e-4,
        () => edit({ kind: 'Speed', speed: form.speed }),
      )}
    </Section>

    <Section title={t('ANIM_Batch_Root')} tip={t('ANIM_Batch_Root_TT')}>
      <Field label="ANIM_Batch_Root_Ground" tip="ANIM_Root_Scale_Ground_TT" bind:value={form.ground} range={factor} />
      <Field
        label="ANIM_Batch_Root_Vertical"
        tip="ANIM_Root_Scale_Vertical_TT"
        bind:value={form.vertical}
        range={factor}
      />
      <Field label="ANIM_Batch_Root_Turn" tip="ANIM_Root_Scale_Turn_TT" bind:value={form.turn} range={factor} />
      {@render wide(t('ANIM_Batch_Root_Button', count), t('ANIM_Batch_Root_TT'), isScaled, scale)}
    </Section>

    <Section title={t('ANIM_Batch_Paste')} tip={pasteTip}>
      <Field
        label="ANIM_Batch_Paste_Frame"
        tip="ANIM_Batch_Paste_Frame_TT"
        bind:value={form.frame}
        range={{ min: 0, max: 100_000, step: 1, perUnit: 1 }}
      />
      {@render layer('layer', 'ANIM_Batch_Layer', 'ANIM_Batch_Layer_TT', 'ANIM_Batch_Layer_Hint')}
      {@render wide(
        copied ? t('ANIM_Batch_Paste_Button', copied.count, form.frame) : t('ANIM_Batch_Paste_Button_Empty'),
        pasteTip,
        !!copied,
        () => edit({ kind: 'Paste', frame: form.frame, layer: form.layer }),
      )}
    </Section>

    <Section title={t('ANIM_Batch_Layer_Weight')} tip={t('ANIM_Batch_Layer_Weight_TT')}>
      {@render layer(
        'weightLayer',
        'ANIM_Batch_Weight_Layer',
        'ANIM_Batch_Layer_Weight_TT',
        'ANIM_Batch_Weight_Layer_Hint',
      )}
      <Field
        label="ANIM_Layers_Weight"
        tip="ANIM_Layers_Weight_TT"
        bind:value={form.weight}
        range={{ min: 0, max: 1.5, step: 0.05, perUnit: 100 }}
      />
      {@render wide(
        weightLayer
          ? t('ANIM_Batch_Weight_Button', weightLayer, form.weight.toFixed(2), count)
          : t('ANIM_Batch_Weight_Button_None'),
        t('ANIM_Batch_Layer_Weight_TT'),
        !!weightLayer,
        () => edit({ kind: 'LayerWeight', layer: weightLayer, weight: form.weight }),
      )}
    </Section>
  {/if}
</Page>
