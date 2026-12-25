<!-- How far the clip takes the character, and the ways to change that (`AnimationRootMotionTool.cs`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource } from '$lib/api'
  import { Button, Checkbox, Section, Select, t, tooltip } from '$lib/kit'
  import type { KeyEase } from '../../../bindings/ed-animation/keying'
  import type { AnimationRootEdit, AnimationRootMotion } from '../../../bindings/ed-animation/tools'
  import { ROOT_MOTION } from '../ui/keys.svelte'
  import { run, useAnimations } from '../ui/shared.svelte'
  import Field from './Field.svelte'
  import Gravity from './Gravity.svelte'
  import Page from './Page.svelte'

  const animations = useAnimations()
  const { api, shared } = animations
  const form = shared.tools.root
  const id = $derived(animations.selected?.id)
  const answer = resource<AnimationRootMotion | undefined>(
    () => (id === undefined ? Promise.resolve(undefined) : api.startTask('animation/root-motion', { clip: id }).done),
    { outdated: animations.outdated },
  )
  const now = $derived(answer.value?.clip === id ? answer.value : undefined)
  const travel = $derived(now?.travel ?? undefined)
  $effect(() => {
    const clip = id
    if (clip !== undefined) untrack(() => form.show(clip))
  })
  const selected = resource(() => api.call('animation/bones/selected'), { outdated: animations.keysOutdated })

  const edit = async (edit: AnimationRootEdit) => {
    if (id !== undefined) await api.call('animation/root-motion/edit', { clip: id, edit })
  }
  async function scale() {
    const { ground, vertical, turn } = form
    await edit({ kind: 'Scale', ground, vertical, turn })
    form.unscale()
  }
  const isScaled = $derived(form.ground !== 1 || form.vertical !== 1 || form.turn !== 1)

  const source = $derived(now?.sources.find(({ bone }) => bone === form.bone) ?? now?.sources[0])
  const hasPath = $derived(!!(form.forward || form.sideways || form.upward || form.angle))
  /** `Forward %.2f` without the number, which is in the field. */
  const named = (key: string) => t(key).split('%')[0]!.replace(/ x?$/, '')
  // A step makes no path
  const eases = (['Linear', 'Smooth'] as const).map((ease) => ({ value: ease, label: t(`ANIM_Bones_Ease_${ease}`) }))
  const factor = (min: number) => ({ min, max: 20, step: 0.1, perUnit: 100 })
  const way = { step: 0.1, perUnit: 100 }
</script>

{#snippet wide(text: string, tip: string, enabled: boolean, act: () => Promise<unknown>)}
  <div class="wide">
    <Button tip={t(tip)} disabled={!enabled} onclick={() => run(act())}>{t(text)}</Button>
  </div>
{/snippet}

<Page {animations} clip>
  {#if answer.error && !now}
    <p class="warning">{answer.error.message}</p>
  {:else if now}
    {@render wide('ANIM_Root_Edit_Keys', 'ANIM_Root_Edit_Keys_TT', selected.value?.[0] !== ROOT_MOTION, () =>
      api.call('animation/bones/select', { bone: ROOT_MOTION, add: false }),
    )}
    {#if now.keys}<p class="muted">{t('ANIM_Root_Keys_Count', now.keys)}</p>{/if}
    <Gravity {animations} clip={now.clip} />

    {#if travel}
      <Section title={t('ANIM_Root_Travel_Header')} tip={t('ANIM_Root_Travel_Header_TT')}>
        <p>{t('ANIM_Root_Travel_Ground', travel.ground.toFixed(3), travel.speed.toFixed(2))}</p>
        <p>{t('ANIM_Root_Travel_Vertical', travel.up.toFixed(3))}</p>
        <p>{t('ANIM_Root_Travel_Turn', travel.turn.toFixed(1))}</p>
      </Section>
      <Section title={t('ANIM_Root_Scale_Header')} tip={t('ANIM_Root_Scale_Header_TT')}>
        <Field
          label="ANIM_Batch_Root_Ground"
          tip="ANIM_Root_Scale_Ground_TT"
          bind:value={form.ground}
          range={factor(0)}
        />
        <Field
          label="ANIM_Batch_Root_Vertical"
          tip="ANIM_Root_Scale_Vertical_TT"
          bind:value={form.vertical}
          range={factor(0)}
        />
        <Field label="ANIM_Batch_Root_Turn" tip="ANIM_Root_Scale_Turn_TT" bind:value={form.turn} range={factor(-20)} />
        {@render wide('ANIM_Op_Apply', 'ANIM_Root_Scale_Apply_TT', isScaled, scale)}
      </Section>
      <Section title={t('ANIM_Root_Quick_Header')} tip={t('ANIM_Root_Quick_Header_TT')}>
        {@render wide('ANIM_Root_Flatten', 'ANIM_Root_Flatten_TT', travel.rises, () => edit({ kind: 'Flatten' }))}
        {@render wide('ANIM_Root_Remove_Turn', 'ANIM_Root_Remove_Turn_TT', travel.turns, () =>
          edit({ kind: 'RemoveTurn' }),
        )}
        {@render wide('ANIM_Root_Remove_All', 'ANIM_Root_Remove_All_TT', true, () => edit({ kind: 'RemoveAll' }))}
      </Section>
    {:else}
      <p>{t('ANIM_Root_None')}</p>
      <Section title={t('ANIM_Root_Add_Bone_Header')} tip={t('ANIM_Root_Add_Bone_Header_TT')}>
        {#if source}
          <div class="named">
            <span>{t('ANIM_Retarget_Target_Bone')}</span>
            <Select
              value={String(source.bone)}
              options={now.sources.map(({ bone, name }) => ({ value: String(bone), label: name }))}
              label={t('ANIM_Retarget_Target_Bone')}
              tip={t('ANIM_Root_Add_Bone_TT')}
              onselect={(bone) => void (form.bone = Number(bone))}
            />
          </div>
          <Checkbox
            checked={form.withTurn}
            tip={t('ANIM_Root_Add_Bone_Turn_TT')}
            onchange={(on) => void (form.withTurn = on)}
          >
            {t('ANIM_Root_Add_Bone_Turn')}
          </Checkbox>
          <Checkbox
            checked={form.withVertical}
            tip={t('ANIM_Root_Add_Bone_Vertical_TT')}
            onchange={(on) => void (form.withVertical = on)}
          >
            {t('ANIM_Root_Add_Bone_Vertical')}
          </Checkbox>
          {@render wide('ANIM_Root_Add_Bone_Apply', 'ANIM_Root_Add_Bone_Apply_TT', true, () =>
            edit({ kind: 'FromBone', bone: source.bone, vertical: form.withVertical, turn: form.withTurn }),
          )}
        {:else}
          <p>{t('ANIM_Root_Add_Bone_None')}</p>
        {/if}
      </Section>
      <Section title={t('ANIM_Root_Add_Path_Header')} tip={t('ANIM_Root_Add_Path_Header_TT')}>
        <Field
          label="ANIM_Root_Add_Path_Forward_Format"
          text={named('ANIM_Root_Add_Path_Forward_Format')}
          tip="ANIM_Root_Add_Path_Forward_TT"
          bind:value={form.forward}
          range={way}
        />
        <Field
          label="ANIM_Root_Add_Path_Sideways_Format"
          text={named('ANIM_Root_Add_Path_Sideways_Format')}
          tip="ANIM_Root_Add_Path_Sideways_TT"
          bind:value={form.sideways}
          range={way}
        />
        <Field
          label="ANIM_Root_Add_Path_Up_Format"
          text={named('ANIM_Root_Add_Path_Up_Format')}
          tip="ANIM_Root_Add_Path_Up_TT"
          bind:value={form.upward}
          range={way}
        />
        <Field
          label="ANIM_Root_Add_Path_Turn_Format"
          text={named('ANIM_Root_Add_Path_Turn_Format')}
          tip="ANIM_Root_Add_Path_Turn_TT"
          bind:value={form.angle}
          range={{ step: 5, perUnit: 1 }}
        />
        <div class="named" {@attach tooltip(t('ANIM_Root_Add_Path_Ease_TT'))}>
          <span>{t('ANIM_Bones_Key_Ease')}</span>
          <Select
            value={form.ease}
            options={eases}
            label={t('ANIM_Bones_Key_Ease')}
            onselect={(ease) => void (form.ease = ease as KeyEase)}
          />
        </div>
        {@render wide('ANIM_Root_Add_Path_Apply', 'ANIM_Root_Add_Path_Apply_TT', hasPath, () => {
          const { forward, sideways, upward, angle: turn, ease } = form
          return edit({ kind: 'Path', forward, sideways, upward, turn, ease })
        })}
      </Section>
    {/if}
  {/if}
</Page>
