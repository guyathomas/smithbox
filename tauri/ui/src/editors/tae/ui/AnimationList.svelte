<!-- The animations of the time act that this view shows, in the order of the file. -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import { afterSelecting, Alias, EmptyState, ErrorPanel, IconButton, t, VanillaMark, VirtualList } from '$lib/kit'
  import { defineShortcuts, navigate, settingsOf, shell } from '$lib/shell'
  import type { TimeActPanels } from '../../../bindings/ed-tae/ui'
  import { exportAnimations, importAnimation } from './files'
  import Header from './Header.svelte'
  import { aliasModeOf, aliasStep, animationCog, animationMenu, settingKeys, type AnimationActions } from './menus'
  import NameDialog from './NameDialog.svelte'
  import { run, useTimeActs } from './shared.svelte'

  const timeActs = useTimeActs()
  const { api, view, answer } = timeActs
  const panel = $derived(answer.value)
  const settings = settingsOf(settingKeys)
  let filter = $state.raw({ text: '', exact: false })
  let list = $state<ReturnType<typeof VirtualList>>()

  const active = $derived(panel?.animation ?? undefined)
  const jump = $derived(active === undefined ? undefined : () => run(list!.reveal(active)))
  const step = $derived(aliasStep(settings))
  const aliases = $derived(aliasModeOf(settings))
  const canEditClip = $derived(shell.available.some(({ id }) => id === 'animation'))

  let changed = $state.raw<{ animation: number; name: string; id: string }>()
  /** The row whose menu is open. */
  let chosen: ListRow | undefined

  /** With what is selected once a click or a key before this one has arrived. */
  const onShown = (act: (shown: TimeActPanels) => unknown) =>
    run(afterSelecting(async () => act(await api.call('tae/view/panels', { view: view.view }))))
  type Shown = { animation: number; name: string; panel: TimeActPanels }
  const onAnimation = (act: (shown: Shown) => unknown) => () =>
    onShown((panel) => {
      const { animation, animationName } = panel
      return animation === null ? undefined : act({ animation, name: animationName ?? '', panel })
    })
  const onTimeAct = (act: (timeAct: number, shown: TimeActPanels) => unknown) => () =>
    onShown((panel) => (panel.isReadable && panel.timeAct !== null ? act(panel.timeAct, panel) : undefined))
  type Edit = 'copy' | 'duplicate' | 'delete' | 'revert'
  const edit = (what: Edit) =>
    onAnimation(({ animation }) => api.call(`tae/animation/${what}`, { view: view.view, animation }))

  const actions: AnimationActions = {
    combo: onAnimation(({ animation }) => api.call('tae/combo/add', { view: view.view, animation })),
    copy: edit('copy'),
    duplicate: edit('duplicate'),
    changeId: onAnimation(async ({ animation, name }) => {
      const checked = await api.call('tae/animation/check-id', { animation, text: '' })
      changed = { animation, name, id: checked.current }
    }),
    remove: edit('delete'),
    revert: edit('revert'),
    importFile: onAnimation(({ animation, name, panel }) =>
      importAnimation(api, view.view, animation, name, panel.sourceName ?? ''),
    ),
    exportFile: onAnimation(({ animation }) => exportAnimations(api, view.view, animation, filter)),
    editClip: () => run(navigate(`animation/open/${panel?.sourceName}/${chosen?.cells[4]}`, api.id)),
    register: onAnimation(async ({ animation, panel }) => {
      if (panel.timeAct === null) return
      const link = await api.call('tae/registration', { timeAct: panel.timeAct, animation })
      if (link) await navigate(link, api.id)
    }),
    create: onTimeAct((timeAct, { animation }) =>
      api.call('tae/animation/create', { view: view.view, timeAct, after: animation }),
    ),
    paste: onTimeAct((timeAct) => api.call('tae/animation/paste', { view: view.view, timeAct })),
    sort: onTimeAct((timeAct) => api.call('tae/time-act/sort-animations', { view: view.view, timeAct })),
    exportAll: () => run(exportAnimations(api, view.view, null, filter)),
  }

  const context = 'tae/animations'
  defineShortcuts([
    { id: 'Copy', context, run: actions.copy },
    { id: 'Paste', context, run: actions.paste },
    { id: 'Duplicate', context, run: actions.duplicate },
    { id: 'Delete', context, run: actions.remove },
  ])

  function key(event: KeyboardEvent) {
    if (event.key !== 'F2' || event.repeat || event.target instanceof HTMLInputElement) return
    event.preventDefault()
    actions.changeId()
  }
</script>

{#snippet line(row: ListRow)}
  {const [name = '', alias = '', star = ''] = $derived(row.cells)}
  <span class="name">
    <VanillaMark status={row.vanilla} enabled={settings.values.TimeActEditor_Display_Vanilla_Markers ?? true}>
      {name}{star}
    </VanillaMark>
  </span>
  {#if aliases !== 'Hide'}<Alias text={alias} mode={aliases === 'Truncate' ? 'cut' : 'full'} />{/if}
{/snippet}

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="panel" onkeydown={key}>
    <Header
      title={t('TAE_SelectionWindow_Animation_Header')}
      cog={() => animationCog(panel, settings, jump, actions)}
      bind:filter
      onleave={() => list?.focus()}
    >
      <IconButton
        icon={step.icon}
        label={t('TAE_AnimationWindow_Alias_Display_Menu')}
        tip={step.tip}
        onclick={step.onclick}
      />
      <IconButton
        icon="Crosshairs"
        label={t('TAE_AnimationWindow_Scroll_To_Selected_TT')}
        disabled={!jump}
        onclick={jump}
      />
    </Header>
    <VirtualList
      bind:this={list}
      source="tae/animations"
      args={{ view: view.view, timeAct: panel.timeAct, filter: filter.text, exact: filter.exact }}
      label={t('TAE_SelectionWindow_Animation_Header')}
      row={line}
      multiple={false}
      {active}
      outdated={timeActs.outdated}
      menu={(row) => {
        chosen = row
        return animationMenu(row, panel, settings, canEditClip, actions)
      }}
    >
      {#snippet empty()}{#if filter.text}<EmptyState title={t('KIT_No_Matches')} />{/if}{/snippet}
    </VirtualList>
  </div>
{/if}

{#if changed}
  {const { animation, name, id } = $derived(changed)}
  <NameDialog
    title={t('TAE_AnimationWindow_Change_ID_Title')}
    text={t('TAE_AnimationWindow_Change_ID_Text', name)}
    tip={t('TAE_AnimationWindow_Change_ID_Input_TT')}
    value={id}
    apply={t('TAE_AnimationWindow_Change_ID_Confirm')}
    check={async (text) => {
      const { refusal, name, isSame } = await api.call('tae/animation/check-id', { animation, text })
      return { refusal, isSame, note: name && !isSame ? t('TAE_AnimationWindow_Change_ID_Becomes', name) : undefined }
    }}
    onapply={(text) => api.call('tae/animation/set', { view: view.view, animation, field: 'Id', text: text.trim() })}
    onclose={() => (changed = undefined)}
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
</style>
