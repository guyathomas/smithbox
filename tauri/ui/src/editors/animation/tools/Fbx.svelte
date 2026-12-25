<!-- Clips to FBX files, for Blender and other programs, and takes of such files as clips (`AnimationFbxTool.cs`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { platform, resource, type ApiError, type Task, type TaskOptions } from '$lib/api'
  import { Button, Checkbox, Combo, latest, Progress, Section, Select, t, TextField, tooltip } from '$lib/kit'
  import type {
    FbxFile,
    FbxHandedness,
    FbxExportTo,
    FbxImportInto,
    FbxImportSettings,
    FbxMissingBones,
    FbxReport,
    FbxRootMotion,
  } from '../../../bindings/ed-animation/fbx'
  import type { OfRetargetPreset, RetargetPreset } from '../../../bindings/ed-animation/retarget'
  import { report } from '$lib/shell'
  import { run, useAnimations } from '../ui/shared.svelte'
  import BoneMap from './BoneMap.svelte'
  import Fit from './Fit.svelte'
  import Page from './Page.svelte'

  const animations = useAnimations()
  const { api, shared } = animations
  const form = shared.tools.fbx
  const doc = $derived(animations.open?.doc)
  const id = $derived(animations.selected?.id)
  const name = $derived(animations.selected?.name ?? '')
  const batch = $derived(animations.clips.value?.batch ?? [])
  const busy = $derived(!!form.job.running)
  $effect(() => {
    if (id !== undefined) form.show(id, name)
  })

  const about = resource(
    () => (id === undefined ? Promise.resolve(undefined) : api.startTask('animation/fbx/clip', { clip: id }).done),
    { outdated: animations.outdated },
  )
  const clip = $derived(about.value?.clip === id ? about.value : undefined)

  /** Shows what a long step says at its end. */
  async function work<R>(start: (options: TaskOptions) => Task<R>, done: (result: R) => void) {
    form.report = undefined
    await form.job.run((options) => {
      const task = start(options)
      void task.done.then(done).catch(() => {})
      return task
    })
  }
  const say = (report: FbxReport) => void (form.report = report)

  const handednesses: FbxHandedness[] = ['FlipZ', 'FlipX']
  const files = () => ({ filters: [{ name: 'FBX', extensions: ['fbx'] }], place: 'animation-fbx' })

  // Export

  async function write(clips: number[], to: FbxExportTo) {
    const args = {
      ...{ clips, to, handedness: form.handedness, mesh: form.withMesh },
      rootMotion: form.withMotion,
    }
    await work((options) => api.startTask('animation/fbx/export', args, options), say)
  }
  async function writeFile(clips: number[], fileName?: string) {
    const path = await platform.pickSavePath({ ...files(), title: t('ANIM_Fbx_Export_Dialog'), fileName })
    if (path !== null) await write(clips, { kind: 'File', path })
  }
  async function writeBatch() {
    const clips = [...batch]
    if (form.oneFile) return writeFile(clips)
    const path = await platform.pickFolder({ title: t('ANIM_Fbx_Batch_Folder'), place: 'animation-fbx' })
    if (path !== null) await write(clips, { kind: 'Folder', path })
  }

  // Import

  async function open() {
    if (id === undefined) return
    const path = await platform.pickFile({ ...files(), title: t('ANIM_Fbx_Import_Dialog') })
    if (path === null) return
    const args = { path, clip: id, handedness: form.handedness }
    await work(
      (options) => api.startTask('animation/fbx/open', args, options),
      (file) => form.open(file),
    )
  }
  const file = $derived<FbxFile | undefined>(form.file)
  const motions = $derived<FbxRootMotion[]>(
    file?.rootNodes.length ? ['FromNode', 'FromBone', 'Keep', 'None'] : ['FromBone', 'Keep', 'None'],
  )
  const bones = $derived(clip?.rootBones ?? [])
  const bone = $derived(form.bone !== undefined && bones.includes(form.bone) ? form.bone : bones[0])
  const missing: FbxMissingBones[] = ['KeepClip', 'RestPose']
  const how = $derived<FbxImportSettings>({
    ...{ take: form.take, handedness: form.handedness, retarget: form.retarget, missingBones: form.missing },
    rootMotion: form.motion,
    rootNode: form.motion === 'FromNode' ? (form.node ?? null) : null,
    rootBone: form.motion === 'FromBone' ? (bone ?? null) : null,
  })

  const sample = resource(() =>
    file && id !== undefined ? api.startTask('animation/fbx/take', { clip: id, how }).done : Promise.resolve(undefined),
  )
  const take = $derived(file ? sample.value : undefined)

  // The bone map of another skeleton

  const joints = $derived(form.retarget && take?.joints.length ? take.joints : undefined)
  const of = $derived<OfRetargetPreset | undefined>(joints && { kind: 'File', joints })
  const rig = $derived(of ? `${JSON.stringify(of)}/${animations.open?.set}` : '')
  $effect(() => {
    const name = rig
    if (!name || form.presetOf === name) return
    untrack(() => {
      if (!of) return
      const wanted = of
      ;[form.preset, form.presetOf] = [undefined, name]
      const read = async () => {
        const preset = await api.startTask('animation/retarget/preset', wanted).done
        if (form.presetOf === name) form.preset = preset
      }
      run(read())
    })
  })
  const preset = $derived(joints && form.presetOf === rig ? form.preset : undefined)
  const saving = latest((of: OfRetargetPreset, preset: RetargetPreset) =>
    api.startTask('animation/retarget/preset/save', { of, preset }).done.catch(report),
  )
  function change(change: Partial<RetargetPreset>) {
    if (!preset || !of) return
    form.preset = { ...preset, ...change }
    saving.call(of, form.preset)
  }
  const fit = resource(() =>
    preset && id !== undefined && doc !== undefined
      ? api.startTask('animation/fbx/map', { clip: id, how, preset }).done
      : Promise.resolve(null),
  )
  const map = $derived(preset ? fit.value : undefined)

  async function read(into: FbxImportInto) {
    if (id === undefined) return
    const args = { clip: id, how: $state.snapshot(how), preset: preset ?? null, into }
    await work((options) => api.startTask('animation/fbx/import', args, options), say)
  }
  async function again() {
    if (id === undefined) return
    const args = { clip: id }
    await work((options) => api.startTask('animation/fbx/reimport', args, options), say)
  }
  const isReady = $derived(!busy && !!take && (!form.retarget || !!preset))
</script>

{#snippet failed(error: ApiError | undefined)}
  {#if error}<p class="warning">{error.message}</p>{/if}
{/snippet}

{#snippet pick<T extends string>(
  label: string,
  tip: string,
  value: T,
  options: readonly T[],
  text: (value: T) => string,
  onselect: (value: T) => void,
)}
  <div class="named" {@attach tooltip({ text: t(tip), wide: true })}>
    <span>{t(label)}</span>
    <Select
      {value}
      options={options.map((value) => ({ value, label: text(value) }))}
      label={t(label)}
      onselect={(value) => onselect(value as T)}
    />
  </div>
{/snippet}

<Page {animations} clip>
  <Section title={t('ANIM_Fbx_Settings_Header')} tip={t('ANIM_Fbx_Settings_Header_TT')}>
    {@render pick(
      'ANIM_Fbx_Handedness',
      'ANIM_Fbx_Handedness_TT',
      form.handedness,
      handednesses,
      (value) => t(`ANIM_Fbx_Handedness_${value}`),
      (value) => (form.handedness = value),
    )}
  </Section>

  <Section title={t('ANIM_Fbx_Export_Header')} tip={t('ANIM_Fbx_Export_Header_TT')}>
    <Checkbox
      checked={form.withMotion && (!clip || clip.rootMotion || batch.length > 1)}
      disabled={!!clip && !clip.rootMotion && batch.length < 2}
      tip={t('ANIM_Fbx_Root_Motion_TT')}
      onchange={(on) => void (form.withMotion = on)}
    >
      {t('ANIM_Fbx_Root_Motion')}
    </Checkbox>
    <Checkbox checked={form.withMesh} tip={t('ANIM_Fbx_Include_Mesh_TT')} onchange={(on) => void (form.withMesh = on)}>
      {t('ANIM_Fbx_Include_Mesh')}
    </Checkbox>
    <div class="wide">
      <Button
        tip={t('ANIM_Fbx_Export_Button_TT')}
        disabled={busy || !clip}
        onclick={() => run(writeFile([clip!.clip], `${name}.fbx`))}
      >
        {t('ANIM_Fbx_Export_Button', name)}
      </Button>
    </div>
    {#if batch.length > 1}
      <div class="named" {@attach tooltip({ text: t('ANIM_Fbx_Batch_TT'), wide: true })}>
        <span>{t('ANIM_Fbx_Batch', batch.length)}</span>
        <Select
          value={form.oneFile ? 'one' : 'each'}
          options={[
            { value: 'one', label: t('ANIM_Fbx_Batch_One_File') },
            { value: 'each', label: t('ANIM_Fbx_Batch_Per_Clip') },
          ]}
          label={t('ANIM_Fbx_Batch', batch.length)}
          onselect={(value) => void (form.oneFile = value === 'one')}
        />
      </div>
      <div class="wide">
        <Button tip={t('ANIM_Fbx_Batch_TT')} disabled={busy} onclick={() => run(writeBatch())}>
          {t('ANIM_Fbx_Batch_Button', batch.length)}
        </Button>
      </div>
    {/if}
  </Section>

  <Section title={t('ANIM_Fbx_Import_Header')} tip={t('ANIM_Fbx_Import_Header_TT')}>
    <div class="wide">
      <Button tip={t('ANIM_Fbx_Import_Open_TT')} disabled={busy} onclick={() => run(open())}>
        {t(file ? 'ANIM_Fbx_Import_Open_Other' : 'ANIM_Fbx_Import_Open')}
      </Button>
    </div>
    {#if file}
      <p class="muted" {@attach tooltip({ text: file.path, wide: true })}>{file.name}</p>
      <p class="muted">
        {t('ANIM_Fbx_Import_File_Info', file.models, file.takes.length, file.frameRate, file.axes)}
      </p>
      {#if file.takes.length > 1}
        <div class="named" {@attach tooltip({ text: t('ANIM_Fbx_Import_Take_TT'), wide: true })}>
          <span>{t('ANIM_Fbx_Import_Take')}</span>
          <Combo
            value={form.take}
            options={file.takes.map((take) => ({ value: take, label: take }))}
            label={t('ANIM_Fbx_Import_Take')}
            onselect={(take) => void (form.take = take)}
          />
        </div>
      {/if}
      {@render pick(
        'ANIM_Fbx_Import_Skeleton',
        'ANIM_Fbx_Import_Skeleton_TT',
        form.retarget ? 'Retarget' : 'Same',
        ['Same', 'Retarget'],
        (value) => t(`ANIM_Fbx_Import_Skeleton_${value}`),
        (value) => (form.retarget = value === 'Retarget'),
      )}
      {@render pick(
        'ANIM_Fbx_Import_Root_Motion',
        'ANIM_Fbx_Import_Root_Motion_TT',
        form.motion,
        motions,
        (value) => t(`ANIM_Fbx_Import_Root_${value}`),
        (value) => (form.motion = value),
      )}
      {#if form.motion === 'FromNode'}
        {@render pick(
          'ANIM_Fbx_Import_Root_Node',
          'ANIM_Fbx_Import_Root_Node_TT',
          form.node ?? '',
          file.rootNodes,
          (node) => node,
          (node) => (form.node = node),
        )}
      {:else if form.motion === 'FromBone'}
        {@render pick(
          'ANIM_Fbx_Import_Root_Bone',
          'ANIM_Fbx_Import_Root_Bone_TT',
          bone ?? '',
          bones,
          (bone) => bone,
          (bone) => (form.bone = bone),
        )}
      {/if}
      {#if !form.retarget}
        {@render pick(
          'ANIM_Fbx_Import_Missing',
          'ANIM_Fbx_Import_Missing_TT',
          form.missing,
          missing,
          (value) => t(`ANIM_Fbx_Import_Missing_${value}`),
          (value) => (form.missing = value),
        )}
      {/if}
      <div class="named" {@attach tooltip({ text: t('ANIM_Fbx_Import_New_TT'), wide: true })}>
        <span>{t('ANIM_New_Id_Name')}</span>
        <TextField
          value={form.name}
          target={id}
          label={t('ANIM_New_Id_Name')}
          oncommit={(text, of) => {
            if (of === id) form.name = text.trim()
          }}
        />
      </div>
      {@render failed(sample.error)}
      {#if take && !form.retarget}
        <p class="muted">{t('ANIM_Fbx_Import_Name_Matches', take.matched, take.tracks)}</p>
      {:else if take && !joints}
        <p class="warning">{t('ANIM_Fbx_Import_No_Joints')}</p>
      {:else if take && joints}
        <p class="muted">
          {t(
            'ANIM_Fbx_Import_File_Skeleton',
            joints.length,
            t(take.hasBindPose ? 'ANIM_Fbx_Import_Rest_Bind' : 'ANIM_Fbx_Import_Rest_Properties'),
          )}
        </p>
        {@render failed(fit.error)}
      {/if}
    {/if}
  </Section>

  {#if preset && map && joints}
    <BoneMap
      {map}
      source={joints}
      picks={preset.bones}
      bind:filter={form.bones}
      bind:unmatched={form.unmatched}
      onpick={(bone, from) => change({ bones: { ...preset.bones, [bone]: from } })}
      onclear={() => change({ bones: {} })}
      onselect={(bone) => run(api.call('animation/bones/select', { bone, add: false }))}
    />
    <Section title={t('ANIM_Retarget_Settings')} tip={t('ANIM_Retarget_Settings_TT')}>
      <Fit {preset} scale={map.scale} target={rig} onchange={change} />
    </Section>
  {/if}

  {#if file}
    <div class="line">
      <Button tip={t('ANIM_Fbx_Import_Replace_TT')} disabled={!isReady} onclick={() => run(read({ kind: 'Clip' }))}>
        {t('ANIM_Fbx_Import_Replace', name)}
      </Button>
      <Button
        tip={t('ANIM_Fbx_Import_New_TT')}
        disabled={!isReady || !form.name}
        onclick={() => run(read({ kind: 'New', name: form.name }))}
      >
        {t('ANIM_Fbx_Import_New', form.name)}
      </Button>
    </div>
    {#if file.takes.length > 1}
      <div class="wide">
        <Button tip={t('ANIM_Fbx_Import_All_TT')} disabled={!isReady} onclick={() => run(read({ kind: 'AllTakes' }))}>
          {t('ANIM_Fbx_Import_All', file.takes.length)}
        </Button>
      </div>
    {/if}
  {/if}
  {#if clip?.importedFrom}
    {const from = $derived(clip.importedFrom)}
    <div class="wide">
      <Button tip={t('ANIM_Fbx_Reimport_TT', from.path, from.take)} disabled={busy} onclick={() => run(again())}>
        {t('ANIM_Fbx_Reimport', from.file)}
      </Button>
    </div>
  {/if}

  {#if form.job.running}
    <Progress
      value={form.job.info?.progress ?? null}
      label={form.job.info?.message || t('ANIM_Tool_Fbx')}
      oncancel={() => form.job.cancel()}
    />
  {:else if form.job.error}
    {@render failed(form.job.error)}
  {:else if form.report}
    <p role="status" class={{ warning: form.report.warns }}>{form.report.text}</p>
  {/if}
</Page>
