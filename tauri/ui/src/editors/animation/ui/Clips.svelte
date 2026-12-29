<!-- The clips of the open model (`AnimationClipListView.cs`). The selected one plays; several are what the Batch tool works on. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import type { ListRow } from '$lib/api'
  import {
    afterSelecting,
    Alias,
    aliasMode,
    EmptyState,
    ErrorPanel,
    IconButton,
    t,
    tooltip,
    VirtualList,
  } from '$lib/kit'
  import { defineMenus, defineShortcuts, navigate, report } from '$lib/shell'
  import type { AnimationExportWarning, SelectedAnimationClip } from '../../../bindings/ed-animation/page'
  import Header from '../../hkx/ui/Header.svelte'
  import NameDialog from '../../tae/ui/NameDialog.svelte'
  import ExportCheck from './ExportCheck.svelte'
  import { defineKeyShortcuts } from './keys.svelte'
  import { clipMenu, clipsCog, usedOnlyTip, type ClipActions } from './menus'
  import { run, useAnimations, useSettings } from './shared.svelte'

  const animations = useAnimations()
  const { api, shared, state: answer, clips } = animations
  const settings = useSettings()
  const title = $derived(t('ANIM_Window_Clips'))
  const open = $derived(animations.open)
  const selected = $derived(animations.selected)
  const usedOnly = $derived(settings.values.Interface_AnimationEditor_Clips_Used_Only ?? false)
  const grouped = $derived(settings.values.Interface_AnimationEditor_Clips_Group_By_Category ?? false)
  const knowsUse = $derived(clips.value?.knowsUse ?? true)
  let list = $state<ReturnType<typeof VirtualList>>()
  let search = $state.raw({ text: '', exact: false })
  let shown = $state<number>()

  // Another model is searched anew
  $effect(() => {
    void open?.name
    untrack(() => (search = { text: '', exact: false }))
  })
  // Something else may select a clip that the search hides
  $effect(() => {
    const id = selected?.id
    if (id !== undefined) void untrack(() => show(id))
  })
  async function show(id: number) {
    if ((await list?.reveal(id)) === false && search.text) search = { text: '', exact: false }
  }

  let naming = $state.raw<{ what: 'duplicate' | 'rename'; clip: SelectedAnimationClip; name: string }>()

  /** With what is selected once a click or a key before this one has arrived. */
  const onClip = (act: (clip: SelectedAnimationClip) => unknown) => () =>
    run(
      afterSelecting(async () => {
        const clip = (await api.call('animation/clips/state'))?.selected
        if (clip) await act(clip)
      }),
    )
  const actions: ClipActions = {
    duplicate: onClip(async (clip) => {
      const name = await api.call('animation/clip/free-name', { clip: clip.id })
      naming = { what: 'duplicate', clip, name: name ?? clip.name }
    }),
    rename: onClip((clip) => void (naming = { what: 'rename', clip, name: clip.name })),
    remove: onClip((clip) => api.call('animation/clip/delete', { clip: clip.id })),
    openTimeAct: onClip(async (clip) => {
      const { timeAct } = await api.call('animation/clip/links', { clip: clip.id })
      if (timeAct) await navigate(timeAct, api.id)
    }),
  }
  const openAll = (open: boolean) => run(api.call('animation/category/open-all', { open }))

  defineKeyShortcuts(animations)
  const context = 'animation/clips'
  defineShortcuts([
    { id: 'Duplicate', context, run: actions.duplicate },
    { id: 'Delete', context, run: actions.remove },
  ])
  function key(event: KeyboardEvent) {
    if (event.key !== 'F2' || event.repeat || event.target instanceof HTMLInputElement) return
    event.preventDefault()
    actions.rename()
  }

  let found = $state.raw<AnimationExportWarning[]>()
  const canExport = $derived(!!open && open.unexportedBinders.length > 0)
  /** Asks first when something may not work in the game. */
  async function checkAndExport() {
    let warnings: AnimationExportWarning[] = []
    const error = await shared.exporting.run((options) => {
      const task = api.startTask('animation/export/check', null, options)
      void task.done.then((found) => (warnings = found)).catch(() => {})
      return task
    })
    if (error) report(error)
    else if (warnings.length) found = warnings
    else await exportNow()
  }
  async function exportNow() {
    found = undefined
    const error = await shared.exporting.run((options) => api.startTask('animation/export', null, options))
    if (error) report(error)
  }
  defineMenus({
    editor: 'animation',
    file: () => [
      {
        label: t('ANIM_Menu_Export'),
        tip: t('ANIM_Menu_Export_TT'),
        disabled: !canExport || shared.exporting.running,
        onselect: () => void checkAndExport(),
      },
    ],
  })
  const aliasStyle = $derived(aliasMode(settings.values.Interface_AnimationEditor_Clips_Truncate_Aliases))
</script>

{#snippet line(row: ListRow)}
  {#if row.heading}
    <span>{row.cells[0]} ({row.cells[1]})</span>
  {:else}
    {const [name = '', alias = '', isNew, mark, binder, state] = $derived(row.cells)}
    <span class="name" {@attach tooltip(name && { text: `${binder}\n${state}`, wide: true })}>
      {name}{isNew ? ` ${t('ANIM_Clips_New_Marker')}` : ''}{mark ? ` ${mark}` : ''}
    </span>
    {#if settings.values.Interface_AnimationEditor_Clips_Display_Aliases ?? true}
      <Alias text={alias} mode={aliasStyle} />
    {/if}
  {/if}
{/snippet}

{#if answer.error && !answer.value}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if answer.value && !open}
  <EmptyState title={t('ANIM_Clips_No_Character')} />
{:else if open}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="panel" onkeydown={key}>
    <Header
      {title}
      start={search}
      cog={() => clipsCog(settings, selected, knowsUse, { ...actions, openAll })}
      onsearch={(text, exact) => (search = { text, exact })}
      onleave={() => list?.focus()}
    >
      <IconButton
        icon="Clone"
        label={t('ANIM_Clips_Duplicate')}
        tip={t('ANIM_Clips_Duplicate_TT')}
        disabled={!selected}
        onclick={actions.duplicate}
      />
      <IconButton
        icon="Pencil"
        label={t('ANIM_Clips_Rename')}
        tip={t('ANIM_Clips_Rename_TT')}
        disabled={!selected}
        onclick={actions.rename}
      />
      <IconButton
        icon="Trash"
        label={t('ANIM_Clips_Delete')}
        tip={t('ANIM_Clips_Delete_TT')}
        disabled={!selected}
        onclick={actions.remove}
      />
      <IconButton
        icon="ExternalLink"
        label={t('ANIM_Open_Time_Act')}
        tip={t(selected?.hasTimeAct ? 'ANIM_Open_Time_Act_TT' : 'ANIM_Open_Time_Act_No_Entry')}
        disabled={!selected?.hasTimeAct}
        onclick={actions.openTimeAct}
      />
      <IconButton
        icon="Filter"
        label={t('ANIM_Clips_Used_Only')}
        tip={t(usedOnlyTip(knowsUse))}
        pressed={usedOnly}
        onclick={() => settings.set({ Interface_AnimationEditor_Clips_Used_Only: !usedOnly })}
      />
      <IconButton
        icon="Folder"
        label={t('ANIM_Clips_Group_By_Category')}
        tip={t('ANIM_Clips_Group_By_Category_TT')}
        pressed={grouped}
        onclick={() => settings.set({ Interface_AnimationEditor_Clips_Group_By_Category: !grouped })}
      />
    </Header>
    {#if open.set.toLowerCase() !== open.name.toLowerCase()}
      <p>{t('ANIM_Clips_Shared_Set', open.set)}</p>
    {/if}
    {#if clips.value}
      {const { count, batch } = $derived(clips.value)}
      <p class="muted">
        {batch.length ? t('ANIM_Clips_Count_Batch', count, batch.length) : t('ANIM_Clips_Count', count)}
        {#if usedOnly && !grouped && shown !== undefined}
          <span class="used">{t('ANIM_Clips_Used_Shown', shown)}</span>
        {/if}
      </p>
    {/if}
    <VirtualList
      wrap={aliasStyle === 'wrap'}
      bind:this={list}
      bind:count={shown}
      source="animation/clip-list"
      args={{ filter: search.text, exact: search.exact, usedOnly, grouped }}
      label={title}
      row={line}
      active={selected?.id}
      outdated={animations.listOutdated}
      ontoggle={(row, open) => run(api.call('animation/category/open', { row: row.id, open }))}
      menu={(row) => (row && !row.heading ? clipMenu({ hasTimeAct: !!row.cells[7] }, actions) : [])}
    >
      {#snippet empty()}
        {#if search.text || usedOnly}<EmptyState title={t('KIT_No_Matches')} />{/if}
      {/snippet}
    </VirtualList>
  </div>
{/if}

{#if naming}
  {const { what, clip, name } = $derived(naming)}
  {const texts = $derived(what === 'duplicate' ? 'ANIM_Clips_Duplicate' : 'ANIM_Clips_Rename')}
  <NameDialog
    title={t(`${texts}_Title`)}
    text={t(`${texts}_Text`, clip.name)}
    tip={t(`${texts}_TT`)}
    value={name}
    apply={t('ANIM_Clips_Prompt_Apply')}
    check={async (text) => {
      const isSame = !text.trim() || (what === 'rename' && text.trim() === clip.name)
      return { isSame, refusal: isSame ? null : await api.call('animation/clip/name-problem', { name: text }) }
    }}
    onapply={(text) => api.startTask(`animation/clip/${what}`, { clip: clip.id, name: text }).done}
    onclose={() => (naming = undefined)}
  />
{/if}

{#if found}
  <ExportCheck
    {found}
    onexport={exportNow}
    onselect={(clip) => run(api.call('animation/clip/select', { clip }))}
    onclose={() => (found = undefined)}
  />
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .name {
    flex: none;
  }

  p {
    flex: none;
    margin: 0;
    padding: 0 0.5rem 0.2rem;
    overflow-wrap: anywhere;
  }

  .used {
    margin-left: 0.6rem;
  }

  .muted {
    color: var(--kit-muted);
  }
</style>
