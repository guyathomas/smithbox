<!-- Takes clips from a character of this or another project, or of a game, and puts them on the open one
     (`AnimationRetargetTool.cs`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource } from '$lib/api'
  import { Button, Checkbox, Combo, latest, Progress, Rows, Section, t, TextField, tooltip } from '$lib/kit'
  import type {
    OfRetargetPreset,
    RetargetClip,
    RetargetExisting,
    RetargetMap,
    RetargetPreset,
    RetargetSource,
  } from '../../../bindings/ed-animation/retarget'
  import { report } from '$lib/shell'
  import { run, useAnimations } from '../ui/shared.svelte'
  import BoneMap from './BoneMap.svelte'
  import Field from './Field.svelte'
  import Page from './Page.svelte'
  import Vector from './Vector.svelte'

  const animations = useAnimations()
  const { api, shared } = animations
  const form = shared.tools.retarget
  const open = $derived(animations.open)
  const doc = $derived(open?.doc)
  const selected = $derived(animations.selected)
  const busy = $derived(!!form.opening.running || !!form.reading.running || !!form.running.running)

  // The source

  const idOf = (source: RetargetSource) =>
    source.kind === 'Current' ? 'current' : source.kind === 'Game' ? `game/${source.game}` : `project/${source.guid}`
  const vanilla = (game: string) => t('ANIM_Retarget_Vanilla_Label', game)
  let known: { source: RetargetSource; name: string }[] = []
  async function sources(): Promise<{ value: string; label: string }[]> {
    const { games, projects } = await api.startTask('animation/retarget/sources').done
    known = [
      { source: { kind: 'Current' }, name: t('ANIM_Retarget_This_Project') },
      ...games.map(({ game, name }) => ({ source: { kind: 'Game' as const, game }, name: vanilla(name) })),
      ...projects.map(({ guid, name, game }) => ({
        source: { kind: 'Project' as const, guid },
        name: `${name} (${game})`,
      })),
    ]
    return known.map(({ source, name }) => ({ value: idOf(source), label: name }))
  }
  async function choose(value: string) {
    const found = known.find(({ source }) => idOf(source) === value)
    if (!found) return
    ;[form.source, form.name, form.characters] = [found.source, found.name, undefined]
    form.drop()
    await read()
  }
  /** Opens the files of the source. */
  async function read() {
    const source = $state.snapshot(form.source)
    await form.opening.run((options) => {
      const task = api.startTask('animation/retarget/open', source, options)
      void task.done.then((characters) => (form.characters = characters)).catch(() => {})
      return task
    })
  }
  $effect(() => {
    if (doc === undefined) return
    untrack(() => {
      if (!form.characters && !form.opening.running && !form.opening.error) void read()
    })
  })

  const characters = $derived(
    (form.characters?.characters ?? []).map(({ id, name }) => ({ value: id, label: name ? `${id}  ${name}` : id })),
  )
  let wanted = $state('')
  async function openCharacter(name: string) {
    form.drop()
    wanted = name
    await form.reading.run((options) => {
      const task = api.startTask('animation/retarget/character', { name }, options)
      void task.done.then((character) => (form.character = character)).catch(() => {})
      return task
    })
  }
  const source = $derived(form.character)
  const isSame = $derived(form.source.kind === 'Current' && source?.set.toLowerCase() === open?.set.toLowerCase())

  // What was set for the pair of skeletons

  const pair = $derived<OfRetargetPreset | undefined>(
    source && form.characters && !isSame
      ? { kind: 'Character', game: form.characters.game, set: source.set }
      : undefined,
  )
  const pairName = $derived(pair && open ? `${JSON.stringify(pair)}/${open.set}` : '')
  $effect(() => {
    const [name, of] = [pairName, pair]
    if (!of || form.presetOf === name) return
    untrack(() => {
      ;[form.preset, form.presetOf, form.template] = [undefined, name, undefined]
      const read = async () => {
        const preset = await api.startTask('animation/retarget/preset', of).done
        if (form.presetOf === name) form.preset = preset
      }
      run(read())
    })
  })
  const saving = latest((of: OfRetargetPreset, preset: RetargetPreset) =>
    api.startTask('animation/retarget/preset/save', { of, preset }).done.catch(report),
  )
  function change(change: Partial<RetargetPreset>) {
    if (!form.preset || !pair) return
    form.preset = { ...form.preset, ...change }
    saving.call(pair, form.preset)
  }
  const preset = $derived(form.preset)

  // The clip whose tracks are used

  const clips = resource(() => (doc === undefined ? Promise.resolve(undefined) : api.call('animation/clips')), {
    outdated: animations.outdated,
  })
  const templates = $derived((clips.value?.clips ?? []).filter(({ isNew }) => !isNew))
  const template = $derived(
    templates.find(({ id }) => id === form.template) ?? templates.find(({ id }) => id === selected?.id) ?? templates[0],
  )
  const intoClip = $derived(form.into === 'Clip')
  const binding = $derived(intoClip ? selected?.id : template?.id)

  const answer = resource<RetargetMap | undefined>(() =>
    preset && source && doc !== undefined
      ? api.startTask('animation/retarget/map', { preset: $state.snapshot(preset), template: binding ?? null }).done
      : Promise.resolve(undefined),
  )
  const map = $derived(preset ? answer.value : undefined)

  // The clips of the source

  const has = (text: string | null | undefined, part: string) => !!text?.toLowerCase().includes(part.toLowerCase())
  const shown = $derived(
    (source?.clips ?? []).filter(({ name, alias }) => !form.clips || has(name, form.clips) || has(alias, form.clips)),
  )
  const used = $derived(new Set(clips.value?.clips.map(({ name }) => name)))
  const count = $derived(form.picked.size)
  function pick({ id }: RetargetClip, on: boolean) {
    if (on) form.picked.add(id)
    else form.picked.delete(id)
  }
  const existing: readonly [RetargetExisting, string][] = [
    ['Replace', 'ANIM_Retarget_Existing_Replace'],
    ['Skip', 'ANIM_Retarget_Existing_Skip'],
    ['NextFree', 'ANIM_Retarget_Existing_Next_Free'],
  ]

  const isReady = $derived(!!preset && !busy && (intoClip ? count === 1 && !!selected : count > 0 && !!template))
  async function start() {
    if (!preset || !template) return
    const into =
      intoClip && selected
        ? { kind: 'Clip' as const, clip: selected.id }
        : { kind: 'SourceId' as const, template: template.id, existing: form.existing }
    const args = { clips: [...form.picked], preset: $state.snapshot(preset), into }
    const error = await form.running.run((options) => api.startTask('animation/retarget/run', args, options))
    if (error) report(error)
  }
</script>

{#snippet progress(job: typeof form.opening, label: string)}
  {#if job.running}
    <Progress value={job.info?.progress ?? null} label={job.info?.message || label} oncancel={() => job.cancel()} />
  {:else if job.error}
    <p class="warning">{job.error.message}</p>
  {/if}
{/snippet}

<Page {animations} none="ANIM_Retarget_Hint">
  <Section title={t('ANIM_Retarget_Source')} tip={t('ANIM_Retarget_Source_TT')}>
    <Combo
      value={idOf(form.source)}
      text={form.name || t('ANIM_Retarget_This_Project')}
      options={sources}
      label={t('ANIM_Retarget_Source')}
      tip={t('ANIM_Retarget_Project_TT')}
      disabled={busy}
      onselect={choose}
    />
    {@render progress(form.opening, t('ANIM_Retarget_Project_Loading'))}
    {#if form.characters}
      <Combo
        value={source?.name ?? ''}
        options={characters}
        label={t('ANIM_Retarget_Pick_Character')}
        placeholder={t('ANIM_Retarget_Pick_Character')}
        disabled={busy}
        onselect={openCharacter}
      />
      {@render progress(form.reading, t('ANIM_Retarget_Character_Loading', wanted))}
      {#if source}
        <p class="muted">
          {t(
            'ANIM_Retarget_Source_Info',
            form.characters.gameName,
            source.set,
            source.bones.length,
            source.clips.length,
          )}
        </p>
      {/if}
      {#if isSame}<p class="muted">{t('ANIM_Retarget_Same_Set', open?.set ?? '')}</p>{/if}
    {/if}
  </Section>

  {#if answer.error}<p class="warning">{answer.error.message}</p>{/if}
  {#if source && !isSame && preset && map}
    <BoneMap
      {map}
      source={source.bones}
      picks={preset.bones}
      bind:filter={form.bones}
      bind:unmatched={form.unmatched}
      onpick={(bone, from) => change({ bones: { ...preset.bones, [bone]: from } })}
      onclear={() => change({ bones: {} })}
      onselect={(bone) => run(api.call('animation/bones/select', { bone, add: false }))}
    />

    <Section title={t('ANIM_Retarget_Settings')} tip={t('ANIM_Retarget_Settings_TT')}>
      <Checkbox
        checked={preset.scale === null}
        tip={t('ANIM_Retarget_Auto_Scale_TT')}
        onchange={(on) => change({ scale: on ? null : map.scale })}
      >
        {t('ANIM_Retarget_Auto_Scale', map.scale.toFixed(3))}
      </Checkbox>
      {#if preset.scale !== null}
        <Field
          label="ANIM_Retarget_Scale"
          tip="ANIM_Retarget_Auto_Scale_TT"
          bind:value={() => preset.scale ?? map.scale, (scale) => change({ scale })}
          range={{ min: 0.01, max: 100, step: 0.05, perUnit: 1000 }}
        />
      {/if}
      <Checkbox
        checked={preset.rootMotion}
        tip={t('ANIM_Retarget_Root_Motion_TT')}
        onchange={(rootMotion) => change({ rootMotion })}
      >
        {t('ANIM_Retarget_Root_Motion')}
      </Checkbox>
      <Vector
        label="ANIM_Retarget_Master_Offset"
        tip="ANIM_Retarget_Master_Offset_TT"
        value={preset.masterOffset}
        digits={3}
        target={pairName}
        onchange={(axis, value, of) => {
          if (of !== pairName) return
          const [x, y, z] = preset.masterOffset
          change({ masterOffset: [axis === 0 ? value : x, axis === 1 ? value : y, axis === 2 ? value : z] })
        }}
      />
      <Checkbox
        checked={preset.levelFirstFrame}
        tip={t('ANIM_Retarget_Level_First_TT')}
        onchange={(levelFirstFrame) => change({ levelFirstFrame })}
      >
        {t('ANIM_Retarget_Level_First')}
      </Checkbox>
      <div class="line">
        <Button
          disabled={preset.masterOffset.every((part) => part === 0)}
          onclick={() => change({ masterOffset: [0, 0, 0] })}
        >
          {t('ANIM_Retarget_Master_Reset')}
        </Button>
      </div>
      <div
        class="named"
        {@attach tooltip({
          text: t(intoClip ? 'ANIM_Retarget_Template_Into_Selected_TT' : 'ANIM_Retarget_Template_TT'),
          wide: true,
        })}
      >
        <span>{t('ANIM_Retarget_Template')}</span>
        <Combo
          value={template ? String(template.id) : ''}
          options={templates.map(({ id, name }) => ({ value: String(id), label: name }))}
          label={t('ANIM_Retarget_Template')}
          disabled={intoClip}
          onselect={(id) => void (form.template = Number(id))}
        />
      </div>
      {#if map.template}
        {const { tracks, masters, untracked } = $derived(map.template)}
        <p class="muted">{t('ANIM_Retarget_Template_Info', tracks, map.bones.length)}</p>
        {#if !masters.length}
          <p class="warning">{t('ANIM_Retarget_Master_None')}</p>
        {:else if preset.levelFirstFrame || preset.masterOffset.some((part) => part !== 0)}
          <p class="muted">{t('ANIM_Retarget_Master_Bones', masters.slice(0, 4).join(', '))}</p>
        {/if}
        {#if untracked.length}
          <p class="warning" {@attach tooltip({ text: untracked.slice(0, 40).join(', '), wide: true })}>
            {t('ANIM_Retarget_Template_Untracked', untracked.length)}
          </p>
        {/if}
      {/if}
    </Section>

    <Section title={t('ANIM_Retarget_Clips')} tip={t('ANIM_Retarget_Clips_TT')}>
      <TextField
        value={form.clips}
        label={`${t('ANIM_Retarget_Clips')} ${t('ANIM_Filter_Hint')}`}
        placeholder={t('ANIM_Filter_Hint')}
        oncommit={(text) => void (form.clips = text)}
      />
      <div class="line">
        <Button onclick={() => shown.forEach((clip) => pick(clip, true))}>
          {t('ANIM_Retarget_Pick_Shown', shown.length)}
        </Button>
        <Button disabled={!count} onclick={() => form.picked.clear()}>{t('ANIM_Retarget_Pick_None')}</Button>
      </div>
      <div class="clips">
        <Rows count={shown.length} key={(at) => shown[at]!.id} aria-label={t('ANIM_Retarget_Clips')}>
          {#snippet row(at: number)}
            {const clip = $derived(shown[at])}
            {#if clip}
              <Checkbox checked={form.picked.has(clip.id)} onchange={(on) => pick(clip, on)}>
                {clip.name}
                {#if clip.target && used.has(clip.target)}
                  <span class="muted">{t('ANIM_Retarget_Clip_Exists')}</span>
                {/if}
                {#if clip.alias}<span class="alias">{clip.alias}</span>{/if}
              </Checkbox>
            {/if}
          {/snippet}
        </Rows>
      </div>

      <div
        role="radiogroup"
        aria-label={t('ANIM_Retarget_Into')}
        {@attach tooltip({ text: t('ANIM_Retarget_Into_TT'), wide: true })}
      >
        <p>{t('ANIM_Retarget_Into')}</p>
        <label>
          <input type="radio" name="retarget-into" value="Clip" bind:group={form.into} />
          {selected ? t('ANIM_Retarget_Into_Selected', selected.name) : t('ANIM_Retarget_Into_Selected_None')}
        </label>
        <label>
          <input type="radio" name="retarget-into" value="SourceId" bind:group={form.into} />
          {t('ANIM_Retarget_Into_Source_Id')}
        </label>
      </div>
      {#if intoClip && !selected}
        <p class="warning">{t('ANIM_Retarget_Into_Select_Clip')}</p>
      {:else if intoClip && count !== 1}
        <p class="warning">{t('ANIM_Retarget_Into_Pick_One', count)}</p>
      {/if}
      {#if !intoClip}
        <div
          role="radiogroup"
          aria-label={t('ANIM_Retarget_Existing')}
          {@attach tooltip({ text: t('ANIM_Retarget_Existing_TT'), wide: true })}
        >
          <p>{t('ANIM_Retarget_Existing')}</p>
          {#each existing as [value, text] (value)}
            <label>
              <input type="radio" name="retarget-existing" {value} bind:group={form.existing} />
              {t(text)}
            </label>
          {/each}
        </div>
      {/if}
      {#if form.running.running}{@render progress(form.running, '')}{/if}
      <div class="wide">
        <Button tip={t('ANIM_Retarget_Run_TT')} disabled={!isReady} onclick={() => void start()}>
          {intoClip && selected ? t('ANIM_Retarget_Run_Into', selected.name) : t('ANIM_Retarget_Run', count)}
        </Button>
      </div>
    </Section>
  {/if}
</Page>

<style>
  .clips {
    display: flex;
    flex-direction: column;
    height: 13rem;
    border: 1px solid var(--ImGui_Border);
  }

  .alias {
    color: var(--ImGui_AliasName_Text);
  }

  label {
    display: block;
  }
</style>
