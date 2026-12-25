<!-- The keys of the main bone, and what is done with those of all that are selected. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource } from '$lib/api'
  import { Button, IconButton, Section, Select, t, Table, tooltip, type TableColumn } from '$lib/kit'
  import { keyText } from '$lib/shell'
  import type { AnimationBoneKeys, AnimationBoneOffset, KeyEase, KeyEdit } from '../../../bindings/ed-animation/keying'
  import { copyOffsets, easeChoices, offsetOf, useKeys } from '../ui/keys.svelte'
  import { run, type Animations, type TypedOffset } from '../ui/shared.svelte'
  import Gravity from './Gravity.svelte'
  import Limb from './Limb.svelte'
  import Slider from './Slider.svelte'
  import Vector from './Vector.svelte'

  interface Props {
    animations: Animations
    /** The main one. */
    bone: number
    isRoot: boolean
  }
  const { animations, bone, isRoot }: Props = $props()
  const { api, shared } = $derived(animations)
  const clock = $derived(shared.clock)
  const form = $derived(shared.bones)
  const id = $derived(animations.selected?.id)
  const { edit, live, clear, cancel } = useKeys({ api: animationsApi(), selected: () => id })
  function animationsApi() {
    return animations.api
  }

  const outdated = (event: Parameters<typeof animations.keysOutdated>[0]) => animations.keysOutdated(event)
  const answer = resource<AnimationBoneKeys | null>(
    () => (id === undefined ? Promise.resolve(null) : api.startTask('animation/bones/keys', { clip: id }).done),
    { outdated },
  )
  const now = $derived(answer.value ?? undefined)
  const frame = $derived(clock.frame)
  // Without the timeline nothing else says how long the clip is
  $effect(() => {
    if (!now || now.clip !== id) return
    const { clip, frames, frameDuration } = now
    untrack(() => clock.show(clip, frames, frameDuration))
  })
  const at = resource<AnimationBoneOffset | null>(
    () => (id === undefined ? Promise.resolve(null) : api.call('animation/bones/at', { clip: id, frame })),
    { outdated },
  )
  const act = (change: KeyEdit) => run(edit(change))

  // The offset as numbers. What is typed stays until another bone or frame is shown, or something else changes the clip

  const about = $derived(id === undefined ? '' : offsetOf(id, bone, frame))
  const typed = $derived(form.offset?.of === about && form.offset.version === now?.version ? form.offset : undefined)
  const shown = $derived(typed ?? at.value ?? { turn: [0, 0, 0] as const, move: [0, 0, 0] as const })
  function type(part: 'turn' | 'move', axis: number, value: number, of: string) {
    if (of !== about || !now) return
    const next: TypedOffset = {
      of,
      version: now.version,
      turn: [...shown.turn] as TypedOffset['turn'],
      move: [...shown.move] as TypedOffset['move'],
    }
    next[part][axis] = value
    form.offset = next
  }

  const withKeys = (tip: string, ...ids: Parameters<typeof keyText>[0][]) =>
    `${tip}\n${t('ANIM_Bones_Key_Shortcuts', ...ids.map((id) => keyText(id) ?? ''))}`
  const withKey = (tip: string, id: Parameters<typeof keyText>[0]) =>
    `${tip}\n${t('ANIM_Clipboard_Shortcut', keyText(id) ?? '')}`

  const canTween = $derived(at.value?.canTween ?? false)
  const columns = $derived<TableColumn[]>([
    { id: 'frame', label: t('ANIM_Bones_Key_Frame'), share: 2 },
    { id: 'turn', label: t('ANIM_Bones_Key_Rotation'), share: 2 },
    { id: 'move', label: t('ANIM_Bones_Key_Move'), share: 2 },
    { id: 'ease', label: t('ANIM_Bones_Key_Ease'), tip: t('ANIM_Bones_Key_Ease_TT'), share: 4 },
    { id: 'delete', label: '', share: 1 },
  ])
  const standard = $derived(
    (['Linear', 'Smooth', 'Hold'] as const).map((ease) => ({ value: ease, label: t(`ANIM_Bones_Ease_${ease}`) })),
  )

  const mirror = $derived.by(() => {
    if (!now) return undefined
    const { count, pair } = now.mirror
    const text =
      count > 1 ? t('ANIM_Mirror_Keys_Several', count) : pair ? t('ANIM_Mirror_Keys', pair) : t('ANIM_Mirror_Keys_None')
    const tip = count
      ? t('ANIM_Mirror_Keys_TT')
      : pair
        ? t('ANIM_Mirror_Keys_Nothing', pair)
        : t('ANIM_Mirror_Keys_No_Pair')
    return { text, tip, count }
  })
</script>

{#if id === undefined}
  <p>{t('ANIM_Clip_None')}</p>
{:else if answer.error}
  <p class="warning">{answer.error.message}</p>
{:else if now}
  <Section title={now.name} tip={t(isRoot ? 'ANIM_Bones_Root_TT' : 'ANIM_Bones_Header_TT')}>
    {#if !now.keys}
      <p>{t('ANIM_Bones_No_Track')}</p>
    {:else}
      {#if now.noRootMotion}<p class="warning">{t('ANIM_Bones_Root_None')}</p>{/if}
      {#if isRoot}<Gravity {animations} clip={id} />{/if}
      {#if now.weightless}
        <p class="warning">{t('ANIM_Layers_Not_Acting', now.weightless, now.name)}</p>
      {:else if now.layer}
        <p class="muted">{t('ANIM_Layers_Keying', now.layer)}</p>
      {/if}
      {#if now.count > 1}<p class="muted">{t('ANIM_Bones_Several_Note', now.count)}</p>{/if}
    {/if}
  </Section>

  {#if now.keys}
    {const copied = $derived(now.copied)}
    {const keys = $derived(now.keys ?? [])}
    <Section title={t('ANIM_Bones_Exact_Header', frame)} tip={t('ANIM_Bones_Exact_Header_TT')}>
      <Vector
        label="ANIM_Bones_Exact_Turn"
        tip={isRoot ? 'ANIM_Bones_Root_Exact_Turn_TT' : 'ANIM_Bones_Exact_Turn_TT'}
        value={shown.turn}
        digits={2}
        target={about}
        single={isRoot}
        onchange={(axis, value, of) => type('turn', axis, value, of)}
      />
      <Vector
        label="ANIM_Bones_Exact_Move"
        tip={isRoot ? 'ANIM_Bones_Root_Exact_Move_TT' : 'ANIM_Bones_Exact_Move_TT'}
        value={shown.move}
        digits={4}
        target={about}
        onchange={(axis, value, of) => type('move', axis, value, of)}
      />
      <div class="line">
        <Button
          tip={withKeys(
            t('ANIM_Bones_Exact_Apply_TT'),
            'AnimationEditor_Apply_Key_First_Frame',
            'AnimationEditor_Apply_Key_Current_Frame',
            'AnimationEditor_Apply_Key_Last_Frame',
          )}
          onclick={() => act({ kind: 'Set', frame, turn: [...shown.turn], move: [...shown.move] })}
        >
          {t('ANIM_Bones_Exact_Apply', frame)}
        </Button>
        <Button tip={t('ANIM_Bones_Exact_Reset_TT')} onclick={() => (form.offset = undefined)}>
          {t('ANIM_Bones_Exact_Reset')}
        </Button>
      </div>
    </Section>

    <Section title={t('ANIM_Bones_Keys_Header', now.name)} tip={t('ANIM_Bones_Keys_Header_TT')}>
      <div class="field">
        <span {@attach tooltip({ text: t('ANIM_Bones_Ease_TT'), wide: true })}>{t('ANIM_Bones_Ease')}</span>
        <Select
          value={now.ease}
          options={standard}
          label={t('ANIM_Bones_Ease')}
          tip={t('ANIM_Bones_Ease_TT')}
          onselect={(ease) => edit({ kind: 'DefaultEase', ease: ease as KeyEase })}
        />
      </div>
      <div
        class="field"
        {@attach tooltip({ text: t(canTween ? 'ANIM_Bones_Tween_TT' : 'ANIM_Bones_Tween_None_TT'), wide: true })}
      >
        <span>{t('ANIM_Bones_Tween')}</span>
        <Slider
          value={form.tween}
          range={{ min: -50, max: 150, step: 1, perUnit: 1 }}
          label={t('ANIM_Bones_Tween')}
          unit="%"
          disabled={!canTween}
          live={(percent) => {
            clock.playing = false
            live(id, { kind: 'Tween', frame, percent })
          }}
          done={(percent) => {
            clear()
            form.tween = percent
            return edit({ kind: 'Tween', frame, percent })
          }}
          cancel={() => run(cancel())}
        />
      </div>
      {#if keys.length}
        <Table
          {columns}
          label={t('ANIM_Bones_Keys_Header', now.name)}
          count={keys.length}
          key={(at) => keys[at]!.frame}
        >
          {#snippet cell(index: number, { id: column }: TableColumn)}
            {const key = $derived(keys[index]!)}
            {#if column === 'frame'}
              <button
                type="button"
                class="frame"
                aria-pressed={key.frame === frame}
                onclick={() => clock.seek(key.frame)}
              >
                {key.frame}
              </button>
            {:else if column === 'turn'}
              {key.turn.toFixed(1)}°
            {:else if column === 'move'}
              {key.move.toFixed(3)}
            {:else if column === 'ease'}
              <Select
                value={key.ease ?? ''}
                target={key.frame}
                options={easeChoices(now.ease)}
                label={`${t('ANIM_Bones_Key_Ease')} ${key.frame}`}
                onselect={(ease, frame) => edit({ kind: 'KeyEase', frame, ease: (ease || null) as KeyEase | null })}
              />
            {:else}
              <IconButton
                plain
                icon="Trash"
                label={`${t('ANIM_Bones_Key_Delete')} ${key.frame}`}
                onclick={() => act({ kind: 'DeleteKey', frame: key.frame })}
              />
            {/if}
          {/snippet}
        </Table>
      {:else}
        <p class="muted">{t('ANIM_Bones_No_Keys')}</p>
      {/if}
      <div class="line">
        <Button
          tip={withKeys(
            t('ANIM_Bones_Add_Zero_Key_TT'),
            'AnimationEditor_Zero_Key_First_Frame',
            'AnimationEditor_Zero_Key_Current_Frame',
            'AnimationEditor_Zero_Key_Last_Frame',
          )}
          onclick={() => act({ kind: 'Zero', frame })}
        >
          {t('ANIM_Bones_Add_Zero_Key', frame)}
        </Button>
        <Button tip={t('ANIM_Bones_Clear_Keys_TT')} disabled={!now.canClear} onclick={() => act({ kind: 'Clear' })}>
          {t('ANIM_Bones_Clear_Keys')}
        </Button>
        {#if !isRoot && mirror}
          <Button tip={mirror.tip} disabled={!mirror.count} onclick={() => act({ kind: 'Mirror' })}>
            {mirror.text}
          </Button>
        {/if}
      </div>
    </Section>

    <Section title={t('ANIM_Clipboard_Header')} tip={t('ANIM_Clipboard_Header_TT')}>
      <div class="line">
        <Button
          tip={t('ANIM_Clipboard_Copy_Offset_TT', now.name, frame)}
          onclick={() => copyOffsets(animations, false)}
        >
          {t('ANIM_Clipboard_Copy_Offset')}
        </Button>
        <Button
          tip={withKey(t('ANIM_Clipboard_Copy_Pose_TT', frame), 'AnimationEditor_Copy_Pose')}
          disabled={!now.hasOffsets}
          onclick={() => copyOffsets(animations, true)}
        >
          {t('ANIM_Clipboard_Copy_Pose')}
        </Button>
        <Button
          tip={withKey(
            copied
              ? t('ANIM_Clipboard_Paste_TT', copied.from, copied.frame, copied.bones.join(', '), frame)
              : t('ANIM_Clipboard_Empty'),
            'AnimationEditor_Paste_Offsets',
          )}
          disabled={!copied}
          onclick={() => act({ kind: 'PasteOffsets', frame })}
        >
          {t('ANIM_Clipboard_Paste', copied?.count ?? 0)}
        </Button>
      </div>
    </Section>

    {#if !isRoot}
      <Limb {animations} clip={id} {now} {edit} />
    {/if}
  {/if}
{/if}

<style>
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .field {
    display: grid;
    grid-template-columns: 7rem minmax(0, 1fr);
    align-items: center;
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  .frame {
    width: 100%;
    padding: 0;
    border: none;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .frame:hover {
    background: var(--ImGui_Selection_Hover);
  }

  .frame[aria-pressed='true'] {
    background: var(--ImGui_Selection);
  }

  .muted {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
