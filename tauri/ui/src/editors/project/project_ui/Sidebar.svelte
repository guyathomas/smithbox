<!-- Every project: the open ones first, then a group for each game, in it by tag. `ProjectSidebar.cs` -->
<script lang="ts">
  import { onMount } from 'svelte'
  import { callApp, onEvent, platform, resource } from '$lib/api'
  import { Button, ContextMenu, Icon, SearchField, t, tooltip, type MenuItem } from '$lib/kit'
  import { report, shell } from '$lib/shell'
  import type { ListedProject } from '../../../bindings/sb-core/app_host'
  import Developer from '../developer/Launcher.svelte'
  import { editor, gameName, guidOf } from './store.svelte'
  import { groupProjects } from './sidebar'

  let filter = $state({ text: '', exact: false })
  const found = resource(
    async () => (filter.text ? await callApp('project/search', { text: filter.text, exact: filter.exact }) : null),
    { outdated: (event) => event.kind === 'projects-changed' },
  )
  const matching = $derived(
    filter.text && found.value
      ? shell.projects.filter((project) => found.value!.includes(guidOf(project)))
      : shell.projects,
  )

  const open = $derived(matching.filter((project) => project.open !== null))
  const groups = $derived(groupProjects(matching, editor.games?.games.map((game) => game.folder) ?? []))

  const SETTING = 'Interface_Project_List_Collapsed_Groups'
  let collapsed = $state.raw<string[]>([])
  let developer = $state(false)
  let request = 0
  async function loadCollapsed() {
    const current = ++request
    const settings = await callApp('settings/get', { keys: [SETTING, 'Developer_Enable_Tools'] })
    if (request !== current) return
    collapsed = settings[SETTING] ?? []
    developer = !!settings.Developer_Enable_Tools
  }
  onMount(() => {
    loadCollapsed().catch(report)
    return onEvent('settings-changed', () => void loadCollapsed().catch(report))
  })

  function toggle(key: string, event: MouseEvent) {
    // The C# program wants a double click here, which must not open the group and close it again
    if (event.detail > 1) return
    collapsed = collapsed.includes(key) ? collapsed.filter((one) => one !== key) : [...collapsed, key]
    callApp('settings/set', { values: { [SETTING]: collapsed } }).catch(report)
  }

  function menu(event: MouseEvent): MenuItem[] {
    const guid = (event.target as Element).closest<HTMLElement>('[data-guid]')?.dataset.guid
    const project = editor.find(guid)
    if (!guid || !project) return []
    const isOpen = project.open !== null
    const busy = shell.loading !== null
    return [
      {
        label: t('PROJECT_Configuration_Global_Context_Load'),
        icon: 'Play',
        disabled: isOpen || busy,
        onselect: () => {
          editor.select(guid)
          void editor.loadOrSwitch(guid)
        },
      },
      {
        label: t('PROJECT_Header_Switch'),
        icon: 'Exchange',
        disabled: !isOpen || busy || project.open === shell.selected,
        onselect: () => void editor.loadOrSwitch(guid),
      },
      {
        label: t('PROJECT_Configuration_Global_Context_Reload'),
        icon: 'Refresh',
        disabled: !isOpen || busy,
        onselect: () => void editor.reload(guid),
      },
      {
        label: t('PROJECT_Configuration_Global_Context_Unload'),
        icon: 'SignOut',
        disabled: !isOpen,
        onselect: () => void editor.unload(guid),
      },
      '-',
      {
        label: t('PROJECT_Configuration_Global_Context_Copy_GUID'),
        onselect: () => void platform.writeClipboard(guid).catch(report),
      },
    ]
  }

  let list: HTMLElement
  function key(event: KeyboardEvent) {
    const step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0
    if (!step) return
    const all = [...list.querySelectorAll<HTMLElement>('button, summary')].filter((one) => one.offsetParent)
    all[all.indexOf(document.activeElement as HTMLElement) + step]?.focus()
    event.preventDefault()
    event.stopPropagation()
  }
</script>

{#snippet entry(project: ListedProject, inOpen: boolean)}
  {const guid = $derived(guidOf(project))}
  {const { name, projectPath, dataPath } = $derived(project.configuration)}
  {const isOpen = $derived(project.open !== null)}
  {const chosen = $derived(editor.selected === guid && !editor.creating)}
  <button
    type="button"
    class={['entry', { open: isOpen, chosen }]}
    data-guid={guid}
    aria-current={chosen ? 'true' : undefined}
    onclick={() => editor.select(guid)}
    ondblclick={() => void editor.loadOrSwitch(guid)}
    {@attach tooltip(t('PROJECT_List_Entry_TT', gameName(project.gameFolder), projectPath, dataPath))}
  >
    {#if isOpen && project.open === shell.selected}<span class="marker"><Icon name="Circle" /></span>{/if}
    <span class="kit-cut">{name || guid}</span>
    {#if inOpen}<span class="short">
        ({t(`EDITOR_Short_Project_Type_${project.gameFolder === 'NONE' ? 'Undefined' : project.gameFolder}`)})
      </span>{/if}
    {#if editor.drafts.has(guid)}<span class="draft" role="img" aria-label={t('KIT_Unsaved')}></span>{/if}
  </button>
{/snippet}

{#snippet heading(key: string, title: string, count: number)}
  <button type="button" class="group" aria-expanded={!collapsed.includes(key)} onclick={(event) => toggle(key, event)}>
    <Icon name={collapsed.includes(key) ? 'CaretRight' : 'CaretDown'} />
    <span class="kit-cut">{title}</span>
    <span class="count">{count}</span>
  </button>
{/snippet}

<div class="sidebar">
  <div class="actions">
    <Button icon="Plus" tip={t('PROJECT_Sidebar_New_Project_TT')} onclick={() => editor.showCreate()}>
      {t('PROJECT_Sidebar_New_Project')}
    </Button>
    <Button icon="Download" tip={t('PROJECT_Sidebar_Import_Project_TT')} onclick={() => void editor.import()}>
      {t('PROJECT_Sidebar_Import_Project')}
    </Button>
    {#if developer}<Developer />{/if}
  </div>
  <div class="search">
    <SearchField
      value={filter.text}
      exact={filter.exact}
      error={found.error?.message}
      onfilter={(text, exact) => (filter = { text, exact })}
      onleave={() => list.querySelector<HTMLElement>('.entry')?.focus()}
    />
  </div>
  <!-- The arrow keys go from one entry to the next -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <nav aria-label={t('PROJECT_List')} bind:this={list} onkeydown={key}>
    <ContextMenu items={menu} label={t('PROJECT_List')}>
      {#if !shell.projects.length}
        <p>{t('PROJECT_Sidebar_No_Projects')}</p>
      {:else if !matching.length}
        <p>{t('KIT_No_Matches')}</p>
      {/if}
      {#if open.length}
        {@render heading('open', t('PROJECT_Sidebar_Open_Header'), open.length)}
        {#if !collapsed.includes('open')}
          {#each open as project (guidOf(project))}{@render entry(project, true)}{/each}
        {/if}
      {/if}
      {#each groups as group (group.key)}
        {@render heading(group.key, gameName(group.folder), group.count)}
        {#if !collapsed.includes(group.key)}
          {#each group.tags as { tag, projects } (tag)}
            {#if tag}
              <details open>
                <summary><Icon name="Folder" /> <span class="kit-cut">{tag}</span></summary>
                {#each projects as project (guidOf(project))}{@render entry(project, false)}{/each}
              </details>
            {:else}
              {#each projects as project (guidOf(project))}{@render entry(project, false)}{/each}
            {/if}
          {/each}
        {/if}
      {/each}
    </ContextMenu>
  </nav>
</div>

<style>
  .sidebar {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.4rem;
    min-height: 0;
    padding: 0.4rem;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  .actions > :global(*) {
    flex: 1 1 auto;
  }

  .search {
    display: flex;
  }

  nav {
    flex: 1;
    min-height: 0;
    padding: 0.2rem;
    overflow: auto;
    border: 1px solid var(--kit-line);
    background: var(--ImGui_ChildBg);
  }

  p {
    margin: 0.4rem;
    color: var(--kit-muted);
  }

  button,
  summary {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    width: 100%;
    min-height: var(--kit-row);
    margin: 0;
    padding: 0 0.4rem;
    border: 0;
    background: transparent;
    color: var(--kit-text);
    font: inherit;
    text-align: start;
    list-style: none;
  }

  .group {
    margin-top: 0.3rem;
    font-weight: 600;
  }

  .group:first-child {
    margin-top: 0;
  }

  .count,
  .short {
    color: var(--kit-muted);
    font-weight: 400;
  }

  .count {
    margin-left: auto;
  }

  .entry {
    padding-left: 1.5rem;
  }

  summary {
    padding-left: 1.5rem;
  }

  details .entry {
    padding-left: 2.6rem;
  }

  button:hover,
  summary:hover {
    background: var(--ImGui_Selection_Hovered, var(--ImGui_Button_Hovered));
  }

  .chosen,
  .chosen:hover {
    background: var(--ImGui_Selection);
  }

  button:focus-visible,
  summary:focus-visible {
    outline-offset: -1px;
  }

  .open {
    color: var(--ImGui_Benefit_Text_Color);
  }

  .marker {
    font-size: 0.6rem;
  }

  .draft {
    flex: none;
    width: 0.45rem;
    height: 0.45rem;
    margin-left: auto;
    border-radius: 50%;
    background: var(--ImGui_Warning_Text_Color);
  }
</style>
