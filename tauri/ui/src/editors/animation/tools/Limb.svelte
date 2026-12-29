<!-- Holds a hand or foot where it is in the world, and finds where it stands on the ground. -->
<script lang="ts">
  import { settingsOf } from '$lib/shell'
  import { Button, Checkbox, Section, t } from '$lib/kit'
  import type { AnimationBoneKeys, KeyEdit } from '../../../bindings/ed-animation/keying'
  import { run, type Animations } from '../ui/shared.svelte'
  import Field from './Field.svelte'

  interface Props {
    animations: Animations
    clip: number
    now: AnimationBoneKeys
    edit: (edit: KeyEdit) => Promise<unknown>
  }
  const { animations, clip, now, edit }: Props = $props()
  const { api, shared } = $derived(animations)
  const { clock, bones: form } = $derived(shared)
  const gizmo = settingsOf(['Viewport_Gizmo_Mode'] as const)
  const last = $derived(now.frames - 1)
  const whole = $derived({ min: 0, max: last, step: 1, perUnit: 1 })
  let plants = $state(true)
  let finds = $state(true)

  const first = $derived(Math.min(form.plant.first, last))
  const end = $derived(Math.min(form.plant.last, last))
  const plant = (ranges: [number, number][]) =>
    run(edit({ kind: 'Plant', ranges, blend: form.blend, keepTurn: form.keepTurn }))

  const about = $derived(`${clip}/${now.name}`)
  const found = $derived(form.found?.of === about ? form.found : undefined)
  async function find() {
    const [of, { version }, { height, speed, minFrames }] = [about, now, form]
    await form.job.run((options) => {
      const task = api.startTask('animation/bones/contacts', { clip, height, speed, minFrames }, options)
      void task.done.then((ranges) => (form.found = { ranges, of, version })).catch(() => {})
      return task
    })
  }
</script>

{#snippet at(which: 'first' | 'last', label: string)}
  <div class="at">
    <Field
      {label}
      tip="ANIM_Ik_Plant_TT"
      bind:value={() => (which === 'first' ? first : end), (value) => (form.plant[which] = value)}
      range={whole}
    />
    <Button tip={t('ANIM_Ik_Here_TT', clock.frame)} onclick={() => (form.plant[which] = clock.frame)}>
      {t('ANIM_Ik_Here')}
    </Button>
  </div>
{/snippet}

<Section title={t('ANIM_Ik_Header')} tip={t('ANIM_Ik_Header_TT')}>
  <p class="muted">
    {now.limb ? t('ANIM_Ik_Chain', ...now.limb) : t('ANIM_Ik_No_Chain', now.name)}
  </p>
  {#if now.limb}
    <Checkbox checked={form.reach} tip={t('ANIM_Ik_Reach_TT')} onchange={(on) => void (form.reach = on)}>
      {t('ANIM_Ik_Reach')}
    </Checkbox>
    {#if form.reach && (gizmo.values.Viewport_Gizmo_Mode ?? 0) !== 0}
      <p class="muted">{t('ANIM_Ik_Reach_Move_Only')}</p>
    {/if}
    <Checkbox checked={form.keepEnd} tip={t('ANIM_Ik_Keep_End_TT')} onchange={(on) => void (form.keepEnd = on)}>
      {t('ANIM_Ik_Keep_End', now.limb[2])}
    </Checkbox>
  {/if}
</Section>
{#if now.limb}
  <Section title={t('ANIM_Ik_Plant')} tip={t('ANIM_Ik_Plant_TT')} bind:open={plants}>
    {#if plants}
      {@render at('first', 'ANIM_Ik_Plant_From')}
      {@render at('last', 'ANIM_Ik_Plant_To')}
      <Field
        label="ANIM_Ik_Plant_Blend"
        tip="ANIM_Ik_Plant_Blend_TT"
        bind:value={form.blend}
        range={{ min: 0, max: 30, step: 1, perUnit: 1 }}
      />
      <Checkbox
        checked={form.keepTurn}
        tip={t('ANIM_Ik_Plant_Keep_Turn_TT')}
        onchange={(on) => void (form.keepTurn = on)}
      >
        {t('ANIM_Ik_Plant_Keep_Turn')}
      </Checkbox>
      <Button tip={t('ANIM_Ik_Plant_TT')} disabled={end < first} onclick={() => plant([[first, end]])}>
        {t('ANIM_Ik_Plant_Button', now.name, first, end)}
      </Button>
    {/if}
  </Section>
  <Section title={t('ANIM_Contacts_Header')} tip={t('ANIM_Contacts_Find_TT')} bind:open={finds}>
    {#if finds}
      <Field
        label="ANIM_Contacts_Height"
        tip="ANIM_Contacts_Height_TT"
        bind:value={form.height}
        range={{ min: 0.001, max: 2, step: 0.01, perUnit: 1000 }}
      />
      <Field
        label="ANIM_Contacts_Speed"
        tip="ANIM_Contacts_Speed_TT"
        bind:value={form.speed}
        range={{ min: 0.01, max: 20, step: 0.05, perUnit: 100 }}
      />
      <Field
        label="ANIM_Contacts_Min_Frames"
        tip="ANIM_Contacts_Min_Frames_TT"
        bind:value={form.minFrames}
        range={{ min: 1, max: 1000, step: 1, perUnit: 1 }}
      />
      <Button tip={t('ANIM_Contacts_Find_TT')} disabled={!!form.job.running} onclick={() => void find()}>
        {t('ANIM_Contacts_Find', now.name)}
      </Button>
      {#if form.job.error}<p class="warning">{form.job.error.message}</p>{/if}
      {#if found}
        {#if found.version !== now.version}<p class="muted">{t('ANIM_Contacts_Stale')}</p>{/if}
        {#if found.ranges.length}
          <div class="ranges">
            {#each found.ranges as [first, last] (first)}
              <Button
                tip={t('ANIM_Contacts_Range_TT')}
                onclick={() => {
                  form.plant = { first, last }
                  clock.seek(first)
                }}
              >
                {t('ANIM_Contacts_Range', first, last)}
              </Button>
            {/each}
          </div>
          <Button tip={t('ANIM_Contacts_Plant_All_TT')} onclick={() => plant($state.snapshot(found.ranges))}>
            {t('ANIM_Contacts_Plant_All', found.ranges.length)}
          </Button>
        {:else}
          <p class="muted">{t('ANIM_Contacts_None')}</p>
        {/if}
      {/if}
    {/if}
  </Section>
{/if}

<style>
  .at {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: baseline;
    gap: 0.4rem;
  }

  .ranges {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .muted {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
