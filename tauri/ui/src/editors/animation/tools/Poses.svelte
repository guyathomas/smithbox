<!-- Offsets of bones that are kept under a name, for any clip of the character (`AnimationPoseLibraryTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, SearchField, Section, t, TextField, tooltip } from '$lib/kit'
  import type { AnimationLayers, AnimationPose, AnimationPoseEdit } from '../../../bindings/ed-animation/tools'
  import { run, useAnimations } from '../ui/shared.svelte'
  import Field from './Field.svelte'
  import Page from './Page.svelte'

  const animations = useAnimations()
  const { api, shared } = animations
  const form = shared.tools.pose
  const open = $derived(animations.open)
  const doc = $derived(open?.doc)
  const id = $derived(animations.selected?.id)
  const frame = $derived(shared.frame)
  const answer = resource(
    () =>
      doc === undefined
        ? Promise.resolve(undefined)
        : api.call('animation/poses', { filter: form.search.text, exact: form.search.exact }),
    { outdated: animations.keysOutdated },
  )
  const poses = $derived(answer.value?.poses ?? [])
  const pose = $derived(poses.find(({ pose }) => pose === form.selected))
  /** What of the clip could be saved. */
  const layers = resource<AnimationLayers | undefined>(
    () => (id === undefined ? Promise.resolve(undefined) : api.startTask('animation/layers', { clip: id }).done),
    { outdated: animations.keysOutdated },
  )
  const active = $derived(layers.value?.layers[layers.value.active])
  const canSave = $derived(!!layers.value?.selected)
  const batch = resource(() => (doc === undefined ? Promise.resolve(undefined) : api.call('animation/batch')), {
    outdated: animations.keysOutdated,
  })

  const edit = (edit: AnimationPoseEdit) => api.call('animation/poses/edit', edit)
  const name = $derived(form.name.trim())
  async function save(what: Extract<AnimationPoseEdit, { kind: 'Save' }>['what']) {
    await edit({ kind: 'Save', name, what })
    form.name = ''
    // It is the last one, which the search may leave out
    form.search = { text: '', exact: false }
    const { count } = await api.call('animation/poses', { filter: '', exact: false })
    form.selected = count - 1
  }
  async function remove(pose: number) {
    await edit({ kind: 'Delete', pose })
    form.selected = undefined
  }

  const tip = ({ from, frame, bones, count }: AnimationPose) =>
    t('ANIM_Poses_Pose_TT', from, frame, bones.join(', ') + (count > bones.length ? ', ...' : ''))
</script>

<Page {animations}>
  {#if answer.error}<p class="warning">{answer.error.message}</p>{/if}
  {#if open && answer.value}
    {const title = $derived(t('ANIM_Poses_Header', open.set, answer.value.count))}
    <Section {title} tip={t('ANIM_Poses_Header_TT')}>
      <SearchField
        value={form.search.text}
        exact={form.search.exact}
        label={title}
        onfilter={(text, exact) => void (form.search = { text, exact })}
      />
      <div class="poses" role="group" aria-label={title}>
        {#if !answer.value.count}<p class="muted">{t('ANIM_Poses_None')}</p>{/if}
        {#each poses as pose (pose.pose)}
          <button
            type="button"
            aria-pressed={pose.pose === form.selected}
            onclick={() => (form.selected = pose.pose)}
            {@attach tooltip({ text: tip(pose), wide: true })}
          >
            {pose.name} ({pose.count})
          </button>
        {/each}
      </div>
    </Section>

    <Section title={t('ANIM_Poses_Save_Header')} tip={t('ANIM_Poses_Save_Header_TT')}>
      <div class="named">
        <span>{t('ANIM_Poses_Name')}</span>
        <TextField
          value={form.name}
          label={t('ANIM_Poses_Name_Hint')}
          placeholder={t('ANIM_Poses_Name_Hint')}
          oncommit={(text) => void (form.name = text)}
        />
      </div>
      <div class="line">
        <Button
          tip={t('ANIM_Poses_Save_Selected_TT', frame)}
          disabled={!name || !canSave}
          onclick={() => id !== undefined && run(save({ kind: 'Selected', clip: id, frame }))}
        >
          {t('ANIM_Poses_Save_Selected')}
        </Button>
        <Button
          tip={t('ANIM_Poses_Save_Keyed_TT', frame)}
          disabled={!name || !active?.keys}
          onclick={() => id !== undefined && run(save({ kind: 'Keyed', clip: id, frame }))}
        >
          {t('ANIM_Poses_Save_Keyed')}
        </Button>
        <Button
          tip={t('ANIM_Poses_Save_Clipboard_TT')}
          disabled={!name || !batch.value?.copied}
          onclick={() => run(save({ kind: 'Copied' }))}
        >
          {t('ANIM_Poses_Save_Clipboard')}
        </Button>
      </div>
    </Section>

    {#if pose}
      {const at = $derived(pose.pose)}
      <Section title={t('ANIM_Poses_Selected_Header', pose.name)} tip={tip(pose)}>
        <div class="named" {@attach tooltip(t('ANIM_Poses_Rename_TT'))}>
          <span>{t('ANIM_Poses_Name')}</span>
          <TextField
            value={pose.name}
            target={at}
            label={t('ANIM_Poses_Name')}
            oncommit={(text, pose) => text.trim() && edit({ kind: 'Rename', pose, name: text })}
          />
        </div>
        <Field
          label="ANIM_Poses_Blend"
          tip="ANIM_Poses_Blend_TT"
          bind:value={form.blend}
          range={{ min: 0, max: 1, step: 0.05, perUnit: 100 }}
        />
        <Checkbox
          checked={form.selectedOnly}
          tip={t('ANIM_Poses_Selected_Only_TT')}
          onchange={(on) => void (form.selectedOnly = on)}
        >
          {t('ANIM_Poses_Selected_Only')}
        </Checkbox>
        <div class="wide">
          <Button
            tip={t('ANIM_Poses_Apply_TT')}
            disabled={id === undefined || !form.blend}
            onclick={() =>
              id !== undefined &&
              run(
                api.call('animation/poses/apply', {
                  ...{ clip: id, pose: at, frame, blend: form.blend, selected: form.selectedOnly },
                }),
              )}
          >
            {t('ANIM_Poses_Apply', pose.name, frame)}
          </Button>
        </div>
        <div class="line">
          <Button tip={t('ANIM_Poses_To_Clipboard_TT')} onclick={() => run(edit({ kind: 'Copy', pose: at }))}>
            {t('ANIM_Poses_To_Clipboard')}
          </Button>
          <Button
            tip={t('ANIM_Poses_Update_TT', frame)}
            disabled={!canSave}
            onclick={() => id !== undefined && run(edit({ kind: 'Update', pose: at, clip: id, frame }))}
          >
            {t('ANIM_Poses_Update')}
          </Button>
          <Button tip={t('ANIM_Poses_Delete_TT')} onclick={() => run(remove(at))}>{t('ANIM_Poses_Delete')}</Button>
        </div>
      </Section>
    {/if}
  {/if}
</Page>

<style>
  .poses {
    overflow: auto;
    box-sizing: border-box;
    height: 12rem;
    padding: 0.2rem;
    border: 1px solid var(--ImGui_Border);
  }

  .poses button {
    display: block;
    width: 100%;
    overflow: hidden;
    padding: 0.05rem 0.3rem;
    border: none;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }

  .poses button:hover {
    background: var(--ImGui_Selection_Hover);
  }

  .poses button[aria-pressed='true'] {
    background: var(--ImGui_Selection);
  }
</style>
