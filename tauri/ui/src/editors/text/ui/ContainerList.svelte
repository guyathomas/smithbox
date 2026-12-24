<!-- The files that hold the texts, by language. A click shows what is in one. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { EmptyState, ErrorPanel, t, tooltip, VanillaMark } from '$lib/kit'
  import { defineMenus, report } from '$lib/shell'
  import type { TextContainerRow } from '../../../bindings/ed-text/ui'
  import Header from './Header.svelte'
  import { containerCog, containerMenu, saveSettings, settingKeys } from './menus'
  import Sections, { type Section } from './Sections.svelte'
  import { syncMenu, toolsMenu, transferMenu } from '../tools/menus'
  import { run, settingsOf, undoAll, useText } from './shared.svelte'

  const text = useText()
  const { api, view } = text
  const panel = $derived(text.panel)
  const settings = settingsOf(settingKeys)
  let list = $state<ReturnType<typeof Sections>>()

  const answer = resource(() => api.call('text/view/containers', { view: view.view }), {
    outdated: (event) => text.outdated(event, null),
  })
  $effect(() => view.describe(panel?.file?.displayName ?? panel?.file?.name ?? panel?.container?.displayName ?? ''))

  // Rust compares files with the game's in the background, and there is no event for each
  $effect(() => {
    let seen: number | undefined
    const timer = setInterval(async () => {
      if (!view.current || document.hidden) return
      const now = await api.call('text/view/status-version').catch(() => seen)
      if (now !== seen && seen !== undefined) answer.refresh()
      seen = now
    }, 2000)
    return () => clearInterval(timer)
  })

  // The other languages are read ahead for the one that links lead to
  const primary = $derived(answer.value?.primaryLanguage)
  let before: string | undefined
  $effect(() => {
    if (before !== undefined && primary !== undefined && primary !== before) run(api.startTask('text/preload').done)
    before = primary ?? before
  })

  const sections = $derived(
    (answer.value?.languages ?? []).flatMap((language) =>
      language.folders.map((folder, at): Section<TextContainerRow> => ({
        key: `${language.language}/${folder.folder ?? ''}`,
        title: folder.title ?? language.title,
        heading: folder.title !== null && at === 0 ? language.title : undefined,
        open: language.isPrimary || !!panel?.searches.containers.text,
        rows: folder.rows,
      })),
    ),
  )
  const about = ({ hint, info }: TextContainerRow) =>
    [
      info.problem,
      hint,
      settings.values.TextEditor_Container_List_Display_Source_Path &&
        t('TEXT_ContainerList_Source_Path_TT', info.path),
    ]
      .filter(Boolean)
      .join('\n\n')

  const sources = resource(() => api.call('text/sync/sources'), {
    outdated: (event) => event.kind === 'settings-changed' || event.kind === 'locale-changed',
  })

  const onsearch = (search: string, exact: boolean) => text.search('Containers', search, exact)
  defineMenus({
    editor: 'text',
    file: () => saveSettings(settings.values, settings.set),
    more: [{ label: 'EDITOR_Menubar_Header_Tools', items: () => toolsMenu(api, view.view, panel) }],
    edit: () => [
      { label: `${t('EDITOR_Menubar_Action_Undo_All')}...`, onselect: () => run(undoAll(api, view.history)) },
    ],
  })
</script>

{#snippet container(row: TextContainerRow)}
  {const tip = $derived(about(row))}
  <span class={['kit-cut', row.info.problem !== null && 'broken']}>
    <VanillaMark status={row.info.vanilla}>
      <span {@attach tooltip(tip || undefined)}>{row.label}{row.info.unsaved ? '*' : ''}</span>
    </VanillaMark>
  </span>
{/snippet}

{#snippet empty()}<EmptyState title={t('TEXT_List_No_Match')} />{/snippet}

{#if (answer.error && !answer.value) || (text.answer.error && !panel)}
  <ErrorPanel error={answer.error ?? text.answer.error} onretry={() => (answer.refresh(), text.answer.refresh())} />
{:else if answer.value && panel}
  <div class="panel">
    <Header
      title={t('TEXT_Window_Container_List')}
      cog={() => containerCog(settings.values, settings.set, panel.searches.containers, onsearch)}
      search={panel.searches.containers}
      {onsearch}
      onleave={() => list?.focus()}
    />
    <Sections
      bind:this={list}
      label={t('TEXT_Window_Container_List')}
      {sections}
      id={(row) => row.info.container}
      name={(row) => row.label}
      row={container}
      {empty}
      onselect={async ({ info }) => {
        await api.call('text/view/select-container', { view: view.view, container: info.container }).catch(report)
      }}
      menu={(row) => [
        ...containerMenu(row, panel),
        ...transferMenu(api, view.view, 'Container'),
        ...syncMenu(api, view.view, sources.value, row.info.container, null),
      ]}
    />
  </div>
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .broken {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
