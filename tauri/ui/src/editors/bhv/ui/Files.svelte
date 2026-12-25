<!-- The binders of the characters and the `.bhv` files in them (`BhvFileList.cs`). It also has the menus of the editor. -->
<script lang="ts">
  import type { Event, ListRow } from '$lib/api'
  import {
    afterSelecting,
    EmptyState,
    ErrorPanel,
    IconButton,
    t,
    tooltip,
    Tree,
    VanillaMark,
    type MenuItem,
    type Outdated,
  } from '$lib/kit'
  import { defineMenus, defineShortcuts } from '$lib/shell'
  import Header from './Header.svelte'
  import { onOff, selectionItems } from './menus'
  import { changeable, run, useBhv, useSettings } from './shared.svelte'

  const bhv = useBhv()
  const { api, view, answer } = bhv
  const settings = useSettings()
  const info = $derived(answer.value)
  const title = $derived(t('BHV_Window_Files'))
  let list = $state<ReturnType<typeof Tree>>()
  let search = $state.raw({ text: '', exact: false })

  $effect(() => view.describe(info?.file ? `${info.file.binder} / ${info.file.name}` : ''))

  // Rust compares files with the game's in the background, and there is no event for each
  $effect(() => {
    let seen: number | undefined
    const timer = setInterval(async () => {
      if (!view.current || document.hidden) return
      const now = await api.call('bhv/status-version').catch(() => seen)
      if (now !== seen) list?.refresh()
      seen = now
    }, 2000)
    return () => clearInterval(timer)
  })

  function outdated(event: Event, docs: number[]): Outdated | undefined {
    if (event.kind === 'locale-changed') return 'list'
    if (event.kind === 'doc-changed') {
      return event.project === api.id && event.docs.some((doc) => docs.includes(doc)) ? 'rows' : undefined
    }
    if (event.kind === 'files-changed') return event.project === api.id ? 'rows' : undefined
    return bhv.isMine(event) ? 'list' : undefined
  }

  const doc = $derived(info?.file?.doc)
  async function jump() {
    if (doc === undefined) return
    await api.call('bhv/files/show')
    list?.reveal(doc)
  }
  // A link or a tool can show a file whose binder is closed
  let followed: number | undefined
  $effect(() => {
    if (doc === followed || !list) return
    followed = doc
    run(jump())
  })

  const all = (key: string, open: boolean): MenuItem => ({
    label: t(`BHV_Cog_${key}`),
    tip: t(`BHV_FileList_${key}_TT`),
    onselect: () => run(api.call('bhv/files/open-all', open)),
  })
  const cog = (): MenuItem[] => [
    {
      label: t('BHV_Cog_Jump_To_Selection'),
      tip: t('BHV_FileList_Jump_TT'),
      disabled: doc === undefined,
      onselect: () => run(jump()),
    },
    all('Expand_All', true),
    all('Collapse_All', false),
  ]

  defineMenus({
    editor: 'behavior',
    file: () => [
      onOff(settings, 'BehaviorEditor_Allow_Unmodified_Save', 'EDITOR_Menubar_Allow_Unmodified_Save'),
      onOff(settings, 'BehaviorEditor_Allow_Automatic_Save', 'EDITOR_Menubar_Allow_Automatic_Save'),
    ],
    edit: () => selectionItems(bhv, info),
    view: () => [
      onOff(settings, 'BehaviorEditor_Properties_Show_Hex', 'BHV_View_Toggle_Hex'),
      onOff(settings, 'BehaviorEditor_Transitions_Game_Order', 'BHV_View_Toggle_Game_Order'),
    ],
  })
  // Not in the tools, whose lists have rows of their own
  const context = ['bhv/files', 'bhv/states', 'bhv/animations', 'bhv/transitions', 'bhv/structures', 'bhv/properties']
  /** With what is selected once a click or a key before this one has arrived. */
  const withTarget = (act: (object: number) => void) => () =>
    run(
      afterSelecting(async () => {
        const target = changeable((await bhv.api.call('bhv/info')).target)
        if (target) act(target.object)
      }),
    )
  defineShortcuts([
    { id: 'Duplicate', context, run: withTarget((object) => bhv.edit({ kind: 'Duplicate', object })) },
    { id: 'Delete', context, run: withTarget(bhv.remove) },
  ])
</script>

{#snippet line(row: ListRow)}
  {const [name = '', about, tip = '', kind] = $derived(row.cells)}
  <span class="line" {@attach tooltip(tip ? { text: tip, wide: true } : undefined)}>
    {#if kind === 'unreadable'}
      <span class="unreadable">{name}</span>
    {:else}
      <VanillaMark status={row.vanilla}>{name}</VanillaMark>
    {/if}
    <span class={['about', 'kit-cut', kind === 'file' && tip && 'old']}>{about}</span>
  </span>
{/snippet}

{#if answer.error && !info}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if info}
  <div class="panel">
    <Header {title} {cog} bind:search onleave={() => list?.focus()}>
      <IconButton
        icon="Crosshairs"
        label={t('BHV_Cog_Jump_To_Selection')}
        tip={t('BHV_FileList_Jump_TT')}
        disabled={doc === undefined}
        onclick={() => run(jump())}
      />
    </Header>
    <Tree
      bind:this={list}
      source="bhv/files"
      args={search}
      label={title}
      row={line}
      multiple={false}
      active={doc}
      {outdated}
      ontoggle={(row, open) => run(api.call('bhv/open', { row: row.id, open }))}
    >
      {#snippet empty()}
        <EmptyState title={t(info.hasBinders ? 'HAVOK_UI_No_Match' : 'BHV_FileList_No_Binders')} />
      {/snippet}
    </Tree>
  </div>
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .line {
    display: flex;
    flex: 1;
    gap: 0.6rem;
    align-items: center;
    min-width: 0;
    height: 100%;
  }

  .about,
  .unreadable {
    min-width: 0;
    color: var(--kit-muted);
  }

  .old {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
